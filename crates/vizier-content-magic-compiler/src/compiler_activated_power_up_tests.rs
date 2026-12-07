use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000193",
        "name": "Generic Upgrade Subject", "layout": "normal",
        "mana_cost": "{2}{R}", "type_line": "Creature",
        "power": "3", "toughness": "2", "keywords": ["Power-up"],
        "oracle_text": text,
    })
    .to_string()
}

pub(crate) fn assert_power_up_compiles_composed_effects_renders_and_round_trips() {
    let ruleset = default_ruleset().expect("ruleset");
    for body in [
        "{5}{R}: Put two +1/+1 counters on this creature.",
        "{5}{U}: Put three +1/+1 counters on this creature.",
        "{1}: Draw a card.",
        "{R}: This creature gets +2/+0 until end of turn.",
    ] {
        let oracle = format!("Power-up — {body}");
        let text = source(&format!(
            "{oracle} (Activate each power-up ability only once. Reduce the cost by its mana cost if it entered this turn.)"
        ));
        let card = compile_json_line(&text, &ruleset).expect("power-up compiles");
        let AbilityAst::ActivatedEffects { activation, .. } = &card.abilities[0].ast else {
            panic!("activation");
        };
        assert_eq!(activation.tracking, ActivationTracking::PowerUp);
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = compile_cardpack_artifact(&text, &evidence).expect("artifact");
        let loaded = load_cardpack(&bytes).expect("loaded");
        assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), bytes);
        assert_eq!(
            loaded.catalog.abilities[0]
                .activation
                .as_ref()
                .expect("activation")
                .tracking,
            ActivationTracking::PowerUp
        );
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).expect("text"), oracle);
    }
}

pub(crate) fn assert_power_up_requires_its_printed_prefix() {
    let ruleset = default_ruleset().expect("ruleset");
    let input = source("{5}{R}: Put two +1/+1 counters on this creature.");
    assert!(compile_json_line(&input, &ruleset).is_err());
    let mut input: serde_json::Value = serde_json::from_str(&input).unwrap();
    input["keywords"] = serde_json::json!([]);
    let ordinary = compile_json_line(&input.to_string(), &ruleset).expect("ordinary activation");
    let AbilityAst::ActivatedEffects { activation, .. } = &ordinary.abilities[0].ast else {
        panic!("activation");
    };
    assert_eq!(activation.tracking, ActivationTracking::None);
    for text in [
        "Power-up",
        "Power-up — {1}: Unknown effect.",
        "Power-up — {1}: Draw a card. Activate only once each turn.",
    ] {
        assert!(
            compile_json_line(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
}
