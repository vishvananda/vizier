use crate::{
    AbilityZone, TriggerSubject, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn assert_source_dies_damage() {
    compiles_and_renders_both_recipients_and_composed_keywords();
    renderer_refuses_a_non_death_trigger_or_different_target_domain();
}

fn catalog(text: &str) -> crate::DefinitionCatalog {
    let ruleset = default_ruleset().unwrap();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007611",
        "name": "Generic Death Damager", "layout": "normal",
        "mana_cost": "{R}", "type_line": "Creature — Elemental",
        "oracle_text": text, "power": "1", "toughness": "1",
        "keywords": if text.starts_with("Flying") { vec!["Flying"] } else { Vec::<&str>::new() }
    })
    .to_string();
    let compiled = compile_oracle_fixture(&source, &ruleset).expect(text);
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    build_catalog(vec![compiled], &linked).unwrap()
}

fn compiles_and_renders_both_recipients_and_composed_keywords() {
    for text in [
        "When this creature dies, it deals 2 damage to you.",
        "When this creature dies, it deals 3 damage to any target.",
        "Flying\nWhen this creature dies, it deals 7 damage to any target.",
    ] {
        let catalog = catalog(text);
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

fn renderer_refuses_a_non_death_trigger_or_different_target_domain() {
    for targeted in [false, true] {
        let text = if targeted {
            "When this creature dies, it deals 3 damage to any target."
        } else {
            "When this creature dies, it deals 2 damage to you."
        };
        let mut catalog = catalog(text);
        catalog.abilities[0].trigger.as_mut().unwrap().to_zone = Some(AbilityZone::Exile);
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(!rendered.errors.is_empty());
        catalog.abilities[0].trigger.as_mut().unwrap().to_zone = Some(AbilityZone::Graveyard);
        if targeted {
            catalog.abilities[0].targets[0].predicate = crate::TargetPredicate::Player;
        } else {
            catalog.abilities[0].trigger.as_mut().unwrap().subject = TriggerSubject::Any;
        }
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(!rendered.errors.is_empty());
    }
}
