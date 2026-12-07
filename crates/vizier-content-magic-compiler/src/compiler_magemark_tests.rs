pub(crate) fn enchanted_creature_bonus_and_death_replacement_compile_and_render() {
    let oracle = "Enchant creature\nCreatures you control that are enchanted get +1/+1.\nIf a creature you control that's enchanted would die, return it to its owner's hand instead.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000711",
        "name": "Generic Necromancer's Magemark",
        "layout": "normal",
        "mana_cost": "{2}{B}",
        "type_line": "Enchantment — Aura",
        "keywords": ["Enchant"],
        "oracle_text": oracle,
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile generic Aura");
    let bonus = compiled
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "continuous.enchanted_creature_bonus")
        .expect("enchanted creature bonus");
    assert!(matches!(
        bonus.spec.effects.as_slice(),
        [crate::EffectSpec::StaticPowerToughness { selector, power: 1, toughness: 1, .. }]
            if selector.controller == crate::StaticControllerScope::SourceController
                && selector.object_relation == crate::StaticObjectRelation::EnchantedByAnyAura
    ));
    assert!(compiled.abilities.iter().any(|ability| {
        ability.spec.effects
            == [crate::EffectSpec::ReplacementEffect(
                crate::ReplacementEffectSpec::EnchantedCreatureWouldDieReturnToHand,
            )]
    }));
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![compiled.clone()],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .expect("catalog")
    .catalog;
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load typed artifact");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
}

pub(crate) fn attached_departure_controller_return_compiles_and_renders() {
    let oracle = "Enchant creature\nAt the beginning of each upkeep, put a plague counter on this Aura.\nEnchanted creature gets -1/-1 for each plague counter on this Aura.\nWhen enchanted creature leaves the battlefield, that creature's controller returns this Aura from its owner's graveyard to the battlefield.";
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000713", "name":"Generic Traveling Aura", "layout":"normal", "type_line":"Enchantment — Aura", "oracle_text":oracle}).to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile generic Aura");
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![compiled.clone()],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog;
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("load typed artifact");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
}

pub(crate) fn assert_attachment_rule_compilation() {
    use crate::compiler_triggers::attached_creature_type_return::tests as shared_type;
    use crate::compiler_triggers::entry_aura_equipment_return::tests as entry;
    enchanted_creature_bonus_and_death_replacement_compile_and_render();
    attached_departure_controller_return_compiles_and_renders();
    shared_type::attached_creature_death_return_is_optional_and_uses_shared_type_candidates();
    shared_type::generic_reins_compiles_and_renders_without_card_identity();
    entry::returns_aura_and_equipment_targets_attached_to_the_host();
    entry::generic_attachment_return_card_compiles_and_renders();
}
