use super::*;

pub(crate) fn assert_magecraft_contract() {
    magecraft_effects_compile_render_and_roundtrip();
    magecraft_metadata_does_not_invent_triggers();
}

fn magecraft_effects_compile_render_and_roundtrip() {
    let base = crate::default_ruleset().unwrap();
    for body in [
        "draw a card.",
        "draw two cards.",
        "you gain 1 life.",
        "you gain 7 life.",
        "put a +1/+1 counter on this creature.",
        "put two +1/+1 counters on this creature.",
        "this creature gets +2/+2 until end of turn.",
        "this creature gets +3/+1 until end of turn.",
    ] {
        for prefix in ["Magecraft — ", ""] {
            let text =
                format!("{prefix}Whenever you cast or copy an instant or sorcery spell, {body}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a821",
                "name": "Generic Magecraft Subject", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "4", "oracle_text": text, "keywords": ["Magecraft"]
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(card.abilities.len(), 1);
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let trigger = loaded.catalog.abilities[0].trigger.as_ref().unwrap();
            assert!(trigger.observes(TriggerEventKind::SpellCast));
            assert!(trigger.observes(TriggerEventKind::SpellCopied));
            assert_eq!(
                trigger.controller_scope,
                crate::TriggerControllerScope::SourceController
            );
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&loaded.catalog).unwrap(),
                if card.abilities[0].display.is_some() {
                    text
                } else {
                    text.replace("two cards", "2 cards")
                        .replace("two +1/+1", "2 +1/+1")
                }
            );
        }
    }
}

fn magecraft_metadata_does_not_invent_triggers() {
    let base = crate::default_ruleset().unwrap();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a822",
        "name": "Generic Near Miss", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "4", "oracle_text": "Magecraft", "keywords": ["Magecraft"]
    });
    assert!(crate::compile_oracle_fixture(&source.to_string(), &base).is_err());
}
