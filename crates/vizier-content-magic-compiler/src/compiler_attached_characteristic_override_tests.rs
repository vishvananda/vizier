const FROGIFY: &str = "Enchanted creature loses all abilities and is a blue Frog creature with base power and toughness 1/1. (It loses all other card types and creature types.)";
const ICHTHYOMORPHOSIS: &str =
    "Enchanted creature loses all abilities and is a blue Fish with base power and toughness 0/1.";
const KASMINA: &str =
    "Enchanted creature loses all abilities and has base power and toughness 1/1.";
const REPROBATION: &str = "Enchanted creature loses all abilities and is a Coward creature with base power and toughness 0/1. (It keeps all supertypes but loses all other types and creature types.)";

pub(crate) fn attached_characteristic_overrides_compile_and_round_trip() {
    tricksters_elk_compiles_and_renders_its_exact_printed_bestow_and_override();
    crate::compiler_static_attached_aura_tests::assert_support();
    crate::compiler_attached_hand_size::tests::compiles_and_renders_attached_hand_size_power_toughness();
    crate::compiler_attached_conditional_keyword::tests::compiles_and_renders_attached_keyword_with_white_or_black_condition();
    crate::compiler_attached_land_characteristics::tests::compiles_and_renders_attached_land_characteristics();
    crate::compiler_attached_land_types::tests::compiles_and_renders_attached_land_types();
    for text in [FROGIFY, ICHTHYOMORPHOSIS, KASMINA, REPROBATION] {
        assert_override(text);
    }
}

fn assert_override(text: &str) {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000a31",
        "name": "Generic Characteristic Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": format!("Enchant creature\n{text}"),
    });
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
    assert_eq!(catalog, loaded.catalog);
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&catalog).unwrap();
    assert_eq!(
        rendered,
        format!("Enchant creature\n{}", text.split(" (").next().unwrap())
    );
}

fn tricksters_elk_compiles_and_renders_its_exact_printed_bestow_and_override() {
    let source = r#"{"oracle_id":"5bca05c1-1c0a-45f4-aa20-69f68b99cd7e","name":"Trickster's Elk","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment Creature — Elk","oracle_text":"Bestow {1}{G} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nEnchanted creature loses all abilities and is a green Elk creature with base power and toughness 3/3.","power":"3","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":["Bestow"]}"#;
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(source, &ruleset).expect("exact Elk source compiles");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(
        rendered,
        "Bestow {1}{G}\nEnchanted creature loses all abilities and is a green Elk creature with base power and toughness 3/3."
    );
}
