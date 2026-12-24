//! Entry replacements keep their typed programs and catalog slots without effect bridges.
use crate::gather::Gather as _;
use crate::oracle_node::CompilePath;

#[test]
fn printed_tapped_and_counter_entries_lower_to_catalog_slots() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for line in [
        r#"{"oracle_id":"2acc1657-d716-41d7-aedf-9b080a58ec83","name":"Shambling Ghoul","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Zombie","oracle_text":"This creature enters tapped.","power":"2","toughness":"3","keywords":[]}"#,
        r#"{"oracle_id":"38517711-e570-4337-b269-addcf8bfdd74","name":"Ivy Elemental","layout":"normal","mana_cost":"{X}{G}","type_line":"Creature — Elemental","oracle_text":"This creature enters with X +1/+1 counters on it.","power":"0","toughness":"0","keywords":[]}"#,
        r#"{"oracle_id":"0481adcd-b66d-432e-80ba-3a4718bb3a7d","name":"Tumble Magnet","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"This artifact enters with three charge counters on it.\n{T}, Remove a charge counter from this artifact: Tap target artifact or creature.","keywords":[]}"#,
    ] {
        let source: crate::CardSource = serde_json::from_str(line).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let card = card.unwrap();
        let node = &card.abilities[0];
        assert!(node.spec.effects.is_empty(), "{}", source.name);
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let entry = &catalog.abilities[0];
        assert!(entry.programs.replacement.is_some(), "{}", source.name);
        assert!(entry.programs.continuous.is_empty(), "{}", source.name);
    }
}

#[test]
fn creature_type_choice_registers_its_complete_vocabulary_from_the_program() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f801","name":"Entry Choice Probe","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a creature type."}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    let node = &card.abilities[0];
    assert!(node.spec.effects.is_empty());
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    for subtype in vizier_content_magic::CREATURE_SUBTYPES.lines() {
        assert!(
            catalog.registries.subtypes.id_for(subtype).is_some(),
            "{subtype}"
        );
    }
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn independent_creature_type_and_color_choices_bind_the_static_selector() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000965","name":"Generic Tribal Veil","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a creature type.\nAs this enchantment enters, choose a color.\nCreatures of the chosen type have fear."}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let choices: Vec<_> = card
        .abilities
        .iter()
        .filter_map(
            |ability| match crate::decode_static_operation(&ability.program) {
                Ok(crate::StaticOperation::EntersChooseValues { choices }) => Some(choices),
                _ => None,
            },
        )
        .flatten()
        .gather();
    assert_eq!(
        choices,
        [
            crate::EntryValueKind::CreatureType,
            crate::EntryValueKind::Color
        ]
    );
    assert!(card.abilities.iter().any(|ability| {
        ability.static_selector.as_ref().is_some_and(|selector| {
            selector.object_relation == crate::StaticObjectRelation::ChosenCreatureType
        })
    }));
    crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}

#[test]
fn conditional_entry_and_chosen_x_lower_to_catalog_slots() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (type_line, cost, text) in [
        (
            "Land",
            "",
            "This land enters tapped unless you control two or more other lands.",
        ),
        (
            "Land",
            "",
            "This land enters tapped unless a player has 13 or less life.",
        ),
        (
            "Creature — Elemental",
            "{X}{G}",
            "This creature enters with X +1/+1 counters on it.",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f802", "name": "Entry Condition Probe",
            "layout": "normal", "mana_cost": cost, "type_line": type_line, "oracle_text": text,
            "power": type_line.contains("Creature").then_some("0"),
            "toughness": type_line.contains("Creature").then_some("0"),
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = result.unwrap();
        let node = &card.abilities[0];
        assert!(node.spec.effects.is_empty(), "{text}");
        crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
    }
}

#[test]
fn altered_entry_program_is_not_admitted_as_the_printed_card() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"2acc1657-d716-41d7-aedf-9b080a58ec83","name":"Shambling Ghoul","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Zombie","oracle_text":"This creature enters tapped.","power":"2","toughness":"3","keywords":[]}"#).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = compiler.compile(&source, &ruleset).unwrap();
    let vizier_rules::Operation::ConstBool { value, .. } =
        &mut card.abilities[0].program.operations[0]
    else {
        panic!("entry tap value")
    };
    *value = false;
    assert!(
        crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete
        )
        .is_err()
    );
}

#[test]
fn simultaneous_tap_and_counter_entry_preserves_the_following_activations() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "20b32052-f66f-4eb8-b56e-00d531907f19",
        "name": "Vivid Marsh", "layout": "normal", "type_line": "Land",
        "oracle_text": "This land enters tapped with two charge counters on it.\n{T}: Add {B}.\n{T}, Remove a charge counter from this land: Add one mana of any color."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .unwrap();
    let ordinals: Vec<_> = card
        .abilities
        .iter()
        .map(|ability| ability.ordinal)
        .collect();
    assert_eq!(ordinals, [0, 0, 1, 2]);
    assert_eq!(
        card.abilities[1].program,
        super::replacement::entry_counters(crate::CounterKind::Charge, Some(2))
    );
    let catalog = crate::compile_catalog(
        &rules,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog;
    assert_eq!(
        catalog
            .abilities
            .iter()
            .filter(|a| a.programs.replacement.is_some())
            .count(),
        2
    );
}
