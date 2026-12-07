//! Disappear is vocabulary for revolt's existing typed departure guard.
use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn disappear_variants_render_and_roundtrip_the_shared_departure_guard() {
    let ruleset = default_ruleset().unwrap();
    for (index, text) in [
        "Flying\nDisappear — At the beginning of your end step, if a permanent left the battlefield under your control this turn, scry 1.",
        "Deathtouch\nDisappear — This creature enters with two +1/+1 counters on it if a permanent left the battlefield under your control this turn.",
        "Disappear — At the beginning of your end step, if a permanent left the battlefield under your control this turn, put a +1/+1 counter on this creature.",
        "Lifelink\nDisappear — When this creature enters, if a permanent left the battlefield under your control this turn, create a 1/1 black Ninja creature token.",
        "Disappear — This creature enters with three +1/+1 counters on it if a permanent left the battlefield under your control this turn.",
        "Disappear — When this creature enters, if a permanent left the battlefield under your control this turn, draw a card.",
    ].iter().enumerate() {
        let mut keywords = vec!["Disappear"];
        for keyword in ["Flying", "Deathtouch", "Lifelink"] {
            if text.starts_with(keyword) {
                keywords.push(keyword);
            }
        }
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 5800 + index),
            "name": "Generic Departure Subject", "layout": "normal",
            "type_line": "Creature — Elf", "mana_cost": "{2}{B}",
            "power": "2", "toughness": "3", "oracle_text": text, "keywords": keywords,
        });
        let card = compile_json_line(&source.to_string(), &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card.clone()], &linked).unwrap();
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), *text);
        let mut revolt_source = source.clone();
        revolt_source["oracle_text"] = text.replace("Disappear", "Revolt").into();
        revolt_source["keywords"] = serde_json::json!(keywords.iter().map(|keyword| {
            if *keyword == "Disappear" { "Revolt" } else { *keyword }
        }).collect::<Vec<_>>());
        let revolt = compile_json_line(&revolt_source.to_string(), &ruleset).unwrap();
        assert_eq!(card.abilities.len(), revolt.abilities.len());
        for (actual, existing) in card.abilities.iter().zip(&revolt.abilities) {
            assert_eq!(actual.ast, existing.ast, "ability words carry no rules");
            assert_eq!(actual.program, existing.program);
            assert_eq!(actual.condition_program, existing.condition_program);
        }
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        // Single-color token presentation is intentionally reconstructed by the codec.
        assert_eq!(decoded.catalog.canonical_hash(), catalog.canonical_hash());
        let rendered = RulesTextRenderer::new(&decoded.catalog, ReminderPolicy::None)
            .render_card(decoded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&decoded.catalog).unwrap(), *text);
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
    }
}

pub(crate) fn named_departure_counter_subjects_render_as_the_source() {
    let ruleset = default_ruleset().unwrap();
    let canonical = "Disappear — At the beginning of your end step, if a permanent left the battlefield under your control this turn, put a +1/+1 counter on this creature.";
    for reference in ["Generic Captain, Departure Expert", "Generic Captain"] {
        let text = format!(
            "Disappear — At the beginning of your end step, if a permanent left the battlefield under your control this turn, put a +1/+1 counter on {reference}."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-0000000058ff",
            "name": "Generic Captain, Departure Expert", "layout": "normal",
            "type_line": "Legendary Creature — Elf", "mana_cost": "{2}{G}",
            "power": "3", "toughness": "3", "oracle_text": text,
        })
        .to_string();
        let card = compile_json_line(&source, &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), canonical);
    }
}
