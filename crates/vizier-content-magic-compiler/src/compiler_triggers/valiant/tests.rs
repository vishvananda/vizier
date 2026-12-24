use crate::TriggerObservationCondition;

pub(crate) fn valiant_compiles_renders_roundtrips_generic_effects() {
    let rules = crate::default_ruleset().unwrap();
    for body in [
        "put a +1/+1 counter on it.",
        "put two +1/+1 counters on it.",
        "tap target creature an opponent controls.",
        "you may discard a card. If you do, draw a card.",
        "it gets +0/+2 until end of turn.",
        "Mice you control get +1/+0 until end of turn.",
        "draw a card.",
    ] {
        for label in ["", "Valiant — "] {
            let text = format!(
                "{label}Whenever this creature becomes the target of a spell or ability you control for the first time each turn, {body}"
            );
            let json = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a110", "name":"Generic Target Adept", "layout":"normal", "mana_cost":"{1}{R}", "type_line":"Creature — Mouse", "power":"2", "toughness":"3", "oracle_text":text, "keywords":["Valiant"]}).to_string();
            let card =
                crate::compile_json_line(&json, &rules).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(card.abilities.len(), 1);
            assert_eq!(
                card.abilities[0]
                    .spec
                    .trigger
                    .as_ref()
                    .unwrap()
                    .observation_condition,
                Some(TriggerObservationCondition::FriendlyTargetOrdinal(1))
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card))
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&loaded.catalog).unwrap(),
                if card.abilities[0].display.is_some() {
                    text
                } else {
                    text.replace("two +1/+1", "2 +1/+1")
                }
            );
        }
    }
}
