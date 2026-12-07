use crate::{EffectSpec, TriggerControllerScope};

fn attached_creature_can_gain_a_triggered_token_ability() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000714","name":"Generic Token Aura","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, create a 1/1 white Human creature token.\""}"#;
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).unwrap_or_else(|coverage| {
        panic!("generic Aura token trigger did not compile: {coverage:?}")
    });
    let trigger = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("granted trigger ability");
    assert_eq!(
        trigger
            .spec
            .trigger
            .as_ref()
            .map(|trigger| trigger.controller_scope),
        Some(TriggerControllerScope::SourceController)
    );
    assert!(matches!(
        trigger.spec.effects.as_slice(),
        [EffectSpec::CreateToken { token, .. }] if token.subtypes == ["Human"]
    ));
}

fn assigned_authority_source_compiles_through_the_generic_grant_path() {
    let source = r#"{"oracle_id":"57bc1106-81a0-4d91-94db-25e3a5f989cb","name":"Commander's Authority","layout":"normal","mana_cost":"{4}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, create a 1/1 white Human creature token.\"","keywords":["Enchant"]}"#;
    assert_roundtrip(source);
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled = crate::compile_json_line(source, &ruleset)
        .unwrap_or_else(|coverage| panic!("assigned Authority did not compile: {coverage:?}"));
    assert!(
        compiled.coverage.diagnostics.is_empty(),
        "assigned Authority coverage: {:?}",
        compiled.coverage.diagnostics
    );
    assert!(compiled.abilities.iter().any(|ability| {
        ability.spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.controller_scope == TriggerControllerScope::SourceController
        })
    }));
}

fn assigned_aura_token_sources_compile_to_typed_triggers() {
    let sources = [
        r#"{"oracle_id":"433e92d2-899a-4eed-98b9-80de5d25494b","name":"Cathar's Call","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has vigilance and \"At the beginning of your end step, create a 1/1 white Human creature token.\"","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"732b1314-68bb-4d3d-9f3f-7e66e763caf5","name":"Followed Footsteps","layout":"normal","mana_cost":"{3}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of your upkeep, create a token that's a copy of enchanted creature.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"c138bd7f-8751-4e96-b54a-d5082e1a491f","name":"Elephant Guide","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/+3.\nWhen enchanted creature dies, create a 3/3 green Elephant creature token.","keywords":["Enchant"]}"#,
    ];
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let mut compiled_cards = Vec::new();
    for source in sources {
        assert_roundtrip(source);
        let compiled = crate::compile_json_line(source, &ruleset).unwrap_or_else(|coverage| {
            panic!("assigned Aura token source did not compile: {coverage:?}")
        });
        assert!(
            compiled.coverage.diagnostics.is_empty(),
            "assigned Aura coverage: {:?}",
            compiled.coverage.diagnostics
        );
        compiled_cards.push(compiled);
    }
    let set_ruleset =
        crate::ruleset_for_cards(&ruleset, &compiled_cards).expect("ruleset for assigned Auras");
    let catalog =
        crate::build_catalog(compiled_cards, &set_ruleset).expect("catalog of assigned Auras");
    if let Err(failure) = crate::validate_rules_text_coverage(&catalog) {
        panic!(
            "assigned Aura rules text did not render: {:?}",
            failure.errors
        );
    }
}

fn assert_roundtrip(source: &str) {
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let text = report.plain_text(&loaded.catalog).unwrap();
    let source: serde_json::Value = serde_json::from_str(source).unwrap();
    assert_eq!(text, source["oracle_text"].as_str().unwrap());
}

pub(crate) fn assert_contracts() {
    attached_creature_can_gain_a_triggered_token_ability();
    assigned_authority_source_compiles_through_the_generic_grant_path();
    assigned_aura_token_sources_compile_to_typed_triggers();
}
