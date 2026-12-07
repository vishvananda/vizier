use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer, TriggerEventKind};

fn compiles_roundtrips_and_renders_from_typed_graph() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (index, modifier) in ["+1/+1", "+2/+2", "+0/+4", "+5/+1", "-2/+3"]
        .into_iter()
        .enumerate()
    {
        let text = format!(
            "Whenever this creature becomes blocked, it gets {modifier} until end of turn."
        );
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 0xb10c0 + index),
            "name": format!("Generic Blocked Subject {index}"), "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "3", "oracle_text": text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let mut pack = crate::load_cardpack(&bytes).expect("load");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let id = pack.catalog.cards[0].id;
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None).render_card(id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).expect("text"), text);
        // A label must never disguise the combined blocking/blocked event as this event.
        let trigger = pack.catalog.abilities[0].trigger.as_mut().expect("trigger");
        trigger.event = TriggerEventKind::BecomesBlocking;
        trigger.additional_events = vec![TriggerEventKind::BecomesBlocked];
        assert!(
            !RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(id)
                .is_complete()
        );
    }
}

// Invoked by the retained combat-role test, preserving its accepted inventory.
pub(crate) fn assert_blocked_pump_contract() {
    compiles_roundtrips_and_renders_from_typed_graph();
}
