use crate::{
    ReminderPolicy, RulesTextRenderer, compile_oracle_fixture, default_ruleset,
    normalize_oracle_for_comparison,
};

pub(crate) fn assert_protection_and_first_strike_render_in_source_order() {
    let ruleset = default_ruleset().expect("ruleset");
    for color in ["white", "red"] {
        for protection_first in [false, true] {
            let protection = format!("Protection from {color}");
            let (oracle_text, keywords, expected) = if protection_first {
                (
                    format!("{protection}\nFirst strike"),
                    ["Protection", "First strike"],
                    format!("{protection}\nFirst strike"),
                )
            } else {
                (
                    format!("First strike, protection from {color}"),
                    ["First strike", "Protection"],
                    format!("First strike, protection from {color}"),
                )
            };
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-0000-0000-00000000f501",
                "name": "Generic Ordered Protection Knight",
                "layout": "normal", "mana_cost": "{R}{R}",
                "type_line": "Creature — Human Knight",
                "oracle_text": oracle_text, "power": "2", "toughness": "2",
                "keywords": keywords,
            });
            let compiled = compile_oracle_fixture(&source.to_string(), &ruleset).expect("compiles");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
                .expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("loaded");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
            let catalog = &loaded.catalog;
            let card = &catalog.cards[0];
            let face = catalog.face(card.default_face).expect("face");
            let source_keywords: Vec<String> =
                keywords.iter().map(|keyword| (*keyword).into()).collect();
            for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
                let renderer = RulesTextRenderer::new(catalog, policy);
                let report = renderer.render_card(card.id);
                assert!(report.is_complete(), "{:?}", report.errors);
                let printed = report.plain_text(catalog).expect("rendered text");
                if policy == ReminderPolicy::None {
                    assert_eq!(printed, expected);
                }
                let current =
                    renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
                assert!(current.is_complete(), "{:?}", current.errors);
                assert_eq!(current.plain_text(catalog).expect("current"), printed);
                assert_eq!(
                    normalize_oracle_for_comparison(&printed, &source_keywords).expect("rendered"),
                    normalize_oracle_for_comparison(&oracle_text, &source_keywords)
                        .expect("Oracle"),
                );
            }
        }
    }
}
