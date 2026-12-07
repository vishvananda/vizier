use super::*;

pub(crate) fn assert_heroic_contract() {
    heroic_effects_compile_render_and_roundtrip_without_card_identity();
}

fn heroic_effects_compile_render_and_roundtrip_without_card_identity() {
    let base = crate::default_ruleset().unwrap();
    for tail in [
        "draw a card.",
        "scry 1.",
        "scry 3.",
        "you gain 2 life.",
        "you gain 7 life.",
        "put a +1/+1 counter on it.",
        "put two +1/+1 counters on it.",
    ] {
        for prefix in ["Heroic — ", ""] {
            let text =
                format!("{prefix}Whenever you cast a spell that targets this creature, {tail}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a711",
                "name": "Generic Heroic Subject", "layout": "normal",
                "type_line": "Creature — Scout", "power": "2", "toughness": "4",
                "oracle_text": text, "keywords": ["Heroic"]
            });
            let card = crate::compile_json_line(&source.to_string(), &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let trigger = card.abilities[0]
                .spec
                .trigger
                .as_ref()
                .expect("heroic trigger");
            assert_eq!(trigger.event, TriggerEventKind::SpellCast);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert_eq!(
                trigger.object_filter,
                Some(TargetSpecPredicate::SpellTargetingSource)
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            assert_eq!(
                loaded.catalog.abilities[0]
                    .trigger
                    .as_ref()
                    .unwrap()
                    .object_filter,
                Some(vizier_content_magic::TargetPredicate::SpellTargetingSource)
            );
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let expected = text.replace("two +1/+1", "2 +1/+1");
            assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        }
    }
}
