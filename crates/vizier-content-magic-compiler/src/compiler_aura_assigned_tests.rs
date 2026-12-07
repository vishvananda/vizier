use crate::{PermanentType, TargetSpecPredicate};

fn compile_aura_selector(text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af02",
        "name": "Generic Permanent Union Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"]
    })
    .to_string();
    crate::compile_json_line(&source, &rules).expect("compile Aura selector")
}

pub(crate) fn leyline_immersion_oracle_text_compiles_and_renders() {
    let source = serde_json::json!({
        "oracle_id": "aa6c4079-72e1-4b2e-bd26-9399298c6105",
        "name": "Leyline Immersion",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant legendary creature\nEnchanted creature has ward {2} and \"{T}: Add five mana in any combination of colors. Spend this mana only to cast spells.\"",
        "keywords": ["Enchant"]
    })
    .to_string();
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules)
        .unwrap_or_else(|failure| panic!("Oracle compilation failed: {:#?}", failure.diagnostics));
    let granted = compiled
        .abilities
        .iter()
        .filter(|ability| !ability.intrinsic)
        .collect::<Vec<_>>();
    assert_eq!(granted.len(), 2);
    assert_ne!(granted[0].ordinal, granted[1].ordinal);
    assert!(granted.iter().any(|ability| {
        ability
            .spec
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.modes.len() == 126)
    }));
    crate::compiler::assert_packet_artifact_round_trip(&source);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
        .expect("link card ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
}

pub(crate) fn enchant_type_unions_compile_to_typed_disjunctions() {
    for (text, types) in [
        (
            "Enchant creature, land, or planeswalker",
            vec![
                PermanentType::Creature,
                PermanentType::Land,
                PermanentType::Planeswalker,
            ],
        ),
        (
            "Enchant creature or land",
            vec![PermanentType::Creature, PermanentType::Land],
        ),
    ] {
        let compiled = compile_aura_selector(text);
        assert!(matches!(
            compiled.abilities[0].spec.targets.as_slice(),
            [target] if target.predicate == TargetSpecPredicate::PermanentTypes(types)
        ));
    }
}

pub(crate) fn attached_type_conditions_round_trip_the_complete_oracle_text() {
    crate::compiler_assigned_aura_oracle_tests::generic_compositions_round_trip_and_reject_other_subjects();
    crate::compiler_assigned_aura_oracle_tests::one_with_the_stars_oracle_compiles();
    crate::compiler_assigned_aura_oracle_tests::pooling_venom_oracle_compiles();
    crate::compiler_assigned_aura_oracle_tests::hard_cover_oracle_compiles();
    crate::compiler_assigned_aura_oracle_tests::prophetic_ravings_oracle_compiles();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af03",
        "name": "Generic Attached Type Conditions",
        "layout": "normal", "type_line": "Enchantment — Aura", "keywords": ["Enchant"],
        "oracle_text": "Enchant creature or land\nAs long as enchanted permanent is a creature, it gets +2/+2.\nAs long as enchanted permanent is a land, it has \"{T}: Add two mana of any one color.\"",
    }).to_string();
    crate::compiler::assert_packet_artifact_round_trip(&source);
}
