use crate::{
    ActivationConditionValue, ActivationTracking, ReminderPolicy, RulesTextRenderer,
    compile_cardpack_artifact, compile_json_line, default_ruleset, draft_evidence, encode_cardpack,
    load_cardpack,
};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009142",
        "name": "Generic Boast Subject", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": ["Boast"]
    })
    .to_string()
}

pub(crate) fn boast_costs_effects_rendering_and_codec_round_trip() {
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Boast — {1}{W}: Tap target creature.",
        "Boast — {1}{R}: This creature deals 1 damage to any target.",
        "Boast — {1}: Target opponent loses 1 life and you gain 1 life.",
        "Boast — {1}{W}: Untap this creature. Put a +1/+1 counter on it.",
        "Boast — {0}: Draw a card.",
        "Boast — {3}: Untap this creature. Put three +1/+1 counters on it.",
        "Boast — {T}, Sacrifice this creature: Draw a card.",
    ] {
        let json = source(text);
        let card = compile_json_line(&json, &ruleset).expect(text);
        let activation = card.abilities[0].spec.activation.as_ref().unwrap();
        assert_eq!(activation.tracking, ActivationTracking::OnceEachTurn);
        assert_eq!(activation.conditions.len(), 1);
        assert_eq!(
            activation.conditions[0].value,
            ActivationConditionValue::SourceAttackedThisTurn
        );
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(
            loaded.catalog.abilities[0]
                .activation
                .as_ref()
                .unwrap()
                .conditions[0]
                .value,
            ActivationConditionValue::SourceAttackedThisTurn
        );
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        let mut changed = loaded.catalog.clone();
        changed.abilities[0]
            .activation
            .as_mut()
            .unwrap()
            .conditions
            .clear();
        assert_ne!(changed.canonical_hash(), loaded.catalog.canonical_hash());
    }
}

pub(crate) fn boast_reminder_multiple_abilities_and_near_misses() {
    let ruleset = default_ruleset().unwrap();
    let text = "Boast — {0}: Draw a card. (Activate only if this creature attacked this turn and only once each turn.)\nBoast — {1}: Put a +1/+1 counter on this creature.";
    let card = compile_json_line(&source(text), &ruleset).unwrap();
    assert_eq!(card.abilities.len(), 2);
    for ability in &card.abilities {
        let activation = ability.spec.activation.as_ref().unwrap();
        assert_eq!(activation.tracking, ActivationTracking::OnceEachTurn);
        assert_eq!(
            activation.conditions[0].value,
            ActivationConditionValue::SourceAttackedThisTurn
        );
    }
    for text in [
        "Boast",
        "Boast — Draw a card.",
        "Boasting — {0}: Draw a card.",
        "Boast — {0}: Draw a card. Activate only once each turn.",
    ] {
        assert!(
            compile_json_line(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
    let ordinary = compile_json_line(&source("{0}: Draw a card."), &ruleset).unwrap();
    let activation = ordinary.abilities[0].spec.activation.as_ref().unwrap();
    assert_eq!(activation.tracking, ActivationTracking::None);
    assert!(activation.conditions.is_empty());
}
