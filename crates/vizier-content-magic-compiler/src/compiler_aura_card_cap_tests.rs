use crate::{ManaColor, PermanentType, TargetSpecPredicate};

pub(crate) fn enchant_nonblack_creature_compiles_to_color_exclusion() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a18",
        "name": "Generic Nonblack Creature Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant nonblack creature",
        "keywords": ["Enchant"]
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &rules).expect("compile Aura selector");
    assert!(matches!(
        compiled.abilities[0].spec.targets.as_slice(),
        [target]
            if matches!(
                &target.predicate,
                TargetSpecPredicate::PermanentCharacteristics { required_types, excluded_colors, .. }
                    if required_types == &vec![PermanentType::Creature]
                        && excluded_colors == &vec![ManaColor::Black]
            )
    ));
}

pub(crate) fn call_to_serve_complete_oracle_text_compiles() {
    assert_packet_roundtrips();
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "bb4be6b2-507c-4d7c-bea4-010670dce3da",
        "name": "Call to Serve",
        "layout": "normal",
        "mana_cost": "{1}{W}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant nonblack creature\nEnchanted creature gets +1/+2, has flying, and is an Angel in addition to its other types.",
        "keywords": ["Enchant"],
        "set": "AVR",
        "collector_number": "9",
        "power": null,
        "toughness": null
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &rules)
        .unwrap_or_else(|failure| panic!("Oracle compilation failed: {:#?}", failure.diagnostics));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
        .expect("link Aura card ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("build Aura catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
}

fn assert_packet_roundtrips() {
    let rules = crate::default_ruleset().expect("ruleset");
    for text in [
        "Enchant creature\nEnchanted creature can't attack or block unless its controller pays {3}.\nActivated abilities of enchanted creature cost {3} more to activate.",
        "Enchant creature\nEnchanted creature gets +1/+2 as long as it's white.\nEnchanted creature has shroud as long as its controller controls another creature.",
        "Enchant creature with another Aura attached to it\nEnchanted creature gets +3/+3 and has first strike, vigilance, and lifelink.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a19",
            "name": "Generic Attachment Composition", "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &rules).expect(text);
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("rules text"),
            text
        );
    }
}
