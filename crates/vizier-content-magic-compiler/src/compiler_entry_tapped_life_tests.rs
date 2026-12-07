use crate::{EffectSpec, ReminderPolicy, RulesTextRenderer, StaticOperation};

fn source(clause: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000913",
        "name": "Generic Threshold Land",
        "layout": "normal",
        "mana_cost": "",
        "type_line": "Land",
        "oracle_text": clause,
        "keywords": [],
    })
    .to_string()
}

pub(crate) fn conditional_tapped_entry_lowers_and_renders_for_arbitrary_thresholds() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for threshold in [1, 13, 25] {
        let oracle =
            format!("This land enters tapped unless a player has {threshold} or less life.");
        let card =
            crate::compile_oracle_fixture(&source(&oracle), &ruleset).expect("conditional entry");
        assert!(matches!(
            card.abilities[0].spec.effects.as_slice(),
            [EffectSpec::EntersTapped { unless: Some(vizier_content_magic::EntryTapException::AnyPlayerLifeAtMost(parsed)) }] if *parsed == threshold
        ));
        assert_eq!(
            crate::decode_static_operation(&card.abilities[0].program),
            Ok(StaticOperation::EntersTappedUnlessAnyPlayerLifeAtMost { threshold })
        );
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered text");
        assert_eq!(rendered, oracle);
    }
}

pub(crate) fn conditional_tapped_land_with_dual_mana_clause_compiles() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"0eec9984-cd11-4a52-9234-469c6a5fb9aa","name":"Abandoned Campground","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped unless a player has 13 or less life.\n{T}: Add {W} or {U}.","keywords":[],"produced_mana":["U","W"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("two-clause land");
    assert_eq!(compiled.abilities.len(), 2);
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered");
    assert_eq!(
        rendered,
        "This land enters tapped unless a player has 13 or less life.\n{T}: Add {W} or {U}."
    );
    crate::validate_rules_text_coverage(&catalog).expect("coverage");
}
