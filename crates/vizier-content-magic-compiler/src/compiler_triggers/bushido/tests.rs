use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

pub(crate) fn bushido_compiles_and_renders_plain_reminder_and_multiple_instances() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (text, keywords, amounts) in [
        ("Bushido 1", vec![], vec![1]),
        (
            "Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)",
            vec!["Bushido"],
            vec![2],
        ),
        ("Bushido 1\nBushido 2", vec!["Bushido"], vec![1, 2]),
        ("Flying, bushido 3", vec!["Flying", "Bushido"], vec![3]),
        ("Bushido 1, bushido 2", vec!["Bushido"], vec![1, 2]),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000b045",
            "name": "Generic Bushido Subject", "layout": "normal",
            "type_line": "Creature — Samurai", "power": "2", "toughness": "3",
            "oracle_text": text, "keywords": keywords,
        })
        .to_string();
        let compiled =
            crate::compiler::compile_oracle_fixture(&source, &ruleset).expect("bushido compile");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed, "{text}");
        assert_eq!(compiled.abilities.len(), amounts.len(), "{text}");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let rendered =
                RulesTextRenderer::new(&catalog, policy).render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let rendered = rendered.plain_text(&catalog).expect("rendered text");
            assert!(
                !rendered.lines().any(|line| line == "Bushido"),
                "{rendered}"
            );
            let lower = rendered.to_lowercase();
            for amount in &amounts {
                assert!(lower.contains(&format!("bushido {amount}")), "{rendered}");
            }
        }
    }
}

// Invoked by the retained combat-role test so the accepted inventory remains stable.
pub(crate) fn assert_bushido_contract() {
    bushido_compiles_and_renders_plain_reminder_and_multiple_instances();
}
