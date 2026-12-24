use vizier_rules::ObjectPredicate;

#[test]
fn selected_static_modifiers_roundtrip_qualified_subtype_subjects() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for text in [
        "Other Vampire creatures you control get +1/+1 and have first strike.",
        "Other Knight creatures you control get +1/+1 and have indestructible.",
        "Other Soldier creatures you control get +0/+1.",
        "Other white Elf creatures your opponents control get +0/+2.",
        "Untapped legendary Elf creatures you control get +2/+3 and have vigilance.",
        "Artifacts or enchantments you control get +1/+1.",
        "All Slivers have shroud.",
        "Other Zombie creatures get +1/+1 and have swampwalk.",
        "Other Zombies get +1/+1 and have deathtouch.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007031",
            "name": "Generic Qualified Subtype Modifier",
            "layout": "normal",
            "type_line": "Enchantment",
            "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("compile {text}: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered text");
        assert_eq!(rendered, text);
    }
}

#[test]
fn colorless_object_set_preserves_its_controller() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Put a +1/+1 counter on each colorless creature you control.",
        "Sorcery",
    );
    let conjuncts = card.abilities[0].selection_conjuncts();
    assert!(
        conjuncts.contains(&ObjectPredicate::Colorless),
        "{conjuncts:?}"
    );
    assert!(
        conjuncts.contains(&ObjectPredicate::ControlledBy(0)),
        "{conjuncts:?}"
    );
}
