use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn inspired_effects_compile_render_and_roundtrip_generically() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, body) in [
        "draw a card.",
        "draw three cards.",
        "you gain 2 life.",
        "you gain 7 life.",
        "put a +1/+1 counter on it.",
        "put two +1/+1 counters on it.",
        "it gets +2/+0 until end of turn.",
        "it gets +3/+2 until end of turn.",
    ]
    .iter()
    .enumerate()
    {
        for labelled in [false, true] {
            let text = format!(
                "{}Whenever this creature becomes untapped, {body}",
                if labelled { "Inspired — " } else { "" }
            );
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 9400 + index),
                "name": format!("Generic Untap Observer {index}"), "layout": "normal",
                "type_line": "Creature — Wizard", "oracle_text": text,
                "power": "3", "toughness": "5", "keywords": if labelled { vec!["Inspired"] } else { vec![] },
            }).to_string();
            let card = compile_oracle_fixture(&source, &ruleset).expect("untap trigger compiles");
            assert!(
                card.card.keywords.is_empty(),
                "ability word is not intrinsic"
            );
            assert_eq!(card.abilities.len(), 1);
            let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
            assert_eq!(trigger.event, TriggerEventKind::BecomesUntapped);
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert!(trigger.intervening_condition.is_none());
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
            let catalog = build_catalog(vec![card.clone()], &linked).expect("catalog");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
            // The node template keeps the number words of the attributed source.
            let expected = if crate::catalog_builder::display::is_node_lowered(&card.abilities[0]) {
                text.clone()
            } else {
                text.replace("put two", "put 2")
                    .replace("draw three", "draw 3")
            };
            assert_eq!(rendered.plain_text(&catalog).expect("text"), expected);
            let evidence = crate::draft_evidence(&[card]).expect("evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("encode");
            let decoded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(decoded.catalog, catalog);
            assert_eq!(crate::encode_cardpack(&decoded).expect("reencode"), bytes);
        }
    }
}
