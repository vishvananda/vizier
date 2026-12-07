use crate::{ManaColor, PermanentType, TargetSpecPredicate};

pub(crate) fn enchant_green_creature_compiles_as_a_color_and_type_target() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af02",
        "name": "Generic Green Creature Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant green creature",
        "keywords": ["Enchant"]
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &rules).expect("compile Aura selector");
    assert!(matches!(
        compiled.abilities[0].spec.targets.as_slice(),
        [target] if matches!(
            &target.predicate,
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_colors,
                ..
            } if required_types == &[PermanentType::Creature]
                && required_colors == &[ManaColor::Green]
        )
    ));
}

pub(crate) fn attached_control_aura_accepts_any_permanent() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af03",
        "name": "Generic Permanent Control Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant permanent\nYou control enchanted permanent.",
        "keywords": ["Enchant"]
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &rules).expect("compile control Aura");
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::StaticControl { selector }]
            if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                && selector.permanent_types == crate::PermanentType::ALL
    ));
}

pub(crate) fn wurmweaver_coil_oracle_compiles() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af06",
        "name": "Generic Wurm Aura",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant green creature\nEnchanted creature gets +6/+6.\n{G}{G}{G}, Sacrifice this Aura: Create a 6/6 green Wurm creature token.",
        "keywords": ["Enchant"]
    })
    .to_string();
    assert_roundtrip(&source, &rules);
}

pub(crate) fn mechanized_production_oracle_compiles() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af04",
        "name": "Mechanized Production",
        "layout": "normal",
        "mana_cost": "{2}{U}{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant artifact you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control eight or more artifacts with the same name as one another, you win the game.",
        "keywords": ["Enchant"]
    })
    .to_string();
    assert_roundtrip(&source, &rules);
}

pub(crate) fn crackling_emergence_oracle_compiles() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af05",
        "name": "Generic Land Emergence Aura",
        "layout": "normal",
        "mana_cost": "{1}{R}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant land you control\nEnchanted land is a 3/3 red Spirit creature with haste. It's still a land.\nIf enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until end of turn.",
        "keywords": ["Enchant"]
    })
    .to_string();
    let compiled = assert_roundtrip(&source, &rules);
    assert!(compiled.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::ReplacementEffect(
            crate::ReplacementEffectSpec::AuraSacrificeForIndestructible,
        )]
    )));
}

fn assert_roundtrip(source: &str, rules: &vizier_rules::Ruleset) -> crate::CompiledCard {
    let card = crate::compile_json_line(source, rules).expect("compile full Aura");
    let linked =
        crate::ruleset_for_cards(rules, std::slice::from_ref(&card)).expect("linked rules");
    crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("draft evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("compile artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load artifact");
    assert_eq!(
        crate::encode_cardpack(&loaded).expect("encode artifact"),
        bytes
    );
    let restored = loaded.catalog;
    let rendered = crate::RulesTextRenderer::new(&restored, crate::ReminderPolicy::None)
        .render_card(restored.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let expected = serde_json::from_str::<serde_json::Value>(source).unwrap()["oracle_text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        rendered.plain_text(&restored).expect("rules text"),
        expected
    );
    card
}

pub(crate) fn assert_packet_contract() {
    enchant_green_creature_compiles_as_a_color_and_type_target();
    attached_control_aura_accepts_any_permanent();
    wurmweaver_coil_oracle_compiles();
    mechanized_production_oracle_compiles();
    crackling_emergence_oracle_compiles();
    crate::compiler_triggers::attached_upkeep_copy_win::tests::attached_artifact_copy_and_same_name_win_trigger_compiles();
    crate::compiler_static::attached_land_animation::tests::attached_land_animation_sets_types_stats_color_and_haste();
}
