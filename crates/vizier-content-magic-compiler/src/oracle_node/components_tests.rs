use crate::{CardSource, OracleGrammarCompiler};
use serde_json::{Value, json};

fn companion() -> Value {
    json!({
        "oracle_id": "460c0f0b-bbf4-4307-9b44-350175d83bfe",
        "name": "Cartographer's Companion", "layout": "normal", "mana_cost": "{3}",
        "type_line": "Artifact Creature — Gnome", "power": "2", "toughness": "1",
        "oracle_text": "When this creature enters, create a Map token. (It's an artifact with \"{1}, {T}, Sacrifice this token: Target creature you control explores. Activate only as a sorcery.\")",
        "keywords": ["Explore"],
        "all_parts": [
            {"id":"dbd8115e-4cb3-49b6-b74f-8fcfa28c6404","component":"combo_piece","name":"Cartographer's Companion","type_line":"Artifact Creature — Gnome","uri":"https://example.com/card"},
            {"id":"64839118-09d2-4645-9d3c-f80755ac781f","component":"token","name":"Map","type_line":"Token Artifact — Map","uri":"https://example.com/token"}
        ]
    })
}

fn parse(value: Value) -> CardSource {
    serde_json::from_value(value).unwrap()
}

#[test]
fn map_token_keeps_its_explore_ability_and_trigger_program() {
    let source = parse(companion());
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let node = compiler.compile(&source, &ruleset).unwrap();
    assert_eq!(
        node.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let node_tokens = node.abilities[0].referenced_tokens().collect::<Vec<_>>();
    assert_eq!(node_tokens.len(), 1);
    assert!(node_tokens[0].abilities.iter().any(|ability| matches!(ability,
        crate::AbilityAst::ActivatedEffects { effects, .. } if matches!(effects.as_slice(), [crate::EffectSpec::Explore]))));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).expect("linked Map catalog");
}

#[test]
fn unsupported_components_and_unrelated_tokens_do_not_validate_explore() {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let mut invalid = companion();
    invalid["all_parts"][1]["component"] = "meld_result".into();
    assert!(compiler.compile(&parse(invalid), &ruleset).is_err());
    // "Explore" names a keyword action, which the metadata cannot state for
    // the card (rule 701). The card does only what its text says.
    let mut unrelated = companion();
    unrelated["oracle_text"] = "When this creature enters, create a Treasure token.".into();
    unrelated["all_parts"][1]["name"] = "Treasure".into();
    let card = compiler
        .compile(&parse(unrelated.clone()), &ruleset)
        .expect("the text alone states the card");
    let tokens = card.abilities[0].referenced_tokens().collect::<Vec<_>>();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].name, "Treasure Token");
    assert!(!card.abilities.iter().any(|ability| {
        ability
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::Explore,
            ))
    }));
    assert!(!tokens[0].abilities.iter().any(|ability| matches!(ability,
        crate::AbilityAst::ActivatedEffects { effects, .. }
            if effects.contains(&crate::EffectSpec::Explore))));
    // A keyword ability that no node carries still refuses the card.
    unrelated["keywords"] = json!(["Explore", "Gravestorm"]);
    assert!(compiler.compile(&parse(unrelated), &ruleset).is_err());
}

#[test]
fn linked_named_conjure_uses_the_node_lowered_component_definition() {
    let part = |id: &str, name: &str, type_line: &str| {
        json!({
            "id": id, "component": "combo_piece", "name": name,
            "type_line": type_line, "uri": "https://example.com/card"
        })
    };
    let parts = vec![
        part(
            "c7006549-62b4-4bca-8690-195debb04ae6",
            "Mox Opal",
            "Legendary Artifact",
        ),
        part(
            "b9e9858f-4cdc-4682-be2f-20f555014b07",
            "Quicksilver Lapidary",
            "Creature — Phyrexian Artificer",
        ),
    ];
    let opal = parse(json!({
        "oracle_id": "de2440de-e948-4811-903c-0bbe376ff64d", "name": "Mox Opal",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Legendary Artifact",
        "oracle_text": "Metalcraft — {T}: Add one mana of any color. Activate only if you control three or more artifacts.",
        "keywords": ["Metalcraft"], "all_parts": parts,
    }));
    let lapidary = parse(json!({
        "oracle_id": "e7b3dab1-7d27-4e57-b66f-542442663b92", "name": "Quicksilver Lapidary",
        "layout": "normal", "mana_cost": "{U}{R}", "type_line": "Creature — Phyrexian Artificer",
        "power": "1", "toughness": "1", "keywords": ["Conjure"], "all_parts": parts,
        "oracle_text": "When Quicksilver Lapidary enters, conjure a card named Mox Opal into your hand."
    }));
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let opal = compiler.compile(&opal, &ruleset).unwrap();
    assert!(crate::catalog_builder::display::is_node_lowered(
        &opal.abilities[0]
    ));
    let lapidary = compiler.compile(&lapidary, &ruleset).unwrap();
    assert_eq!(
        lapidary.named_conjure_dependencies().collect::<Vec<_>>(),
        ["Mox Opal"]
    );
    assert!(lapidary.abilities[0].spec.effects.is_empty());
    assert!(crate::catalog_builder::display::is_node_lowered(
        &lapidary.abilities[0]
    ));
    let cards = vec![opal, lapidary];
    let linked = crate::ruleset_for_cards(&ruleset, &cards).unwrap();
    let catalog = crate::build_catalog(cards, &linked).expect("linked conjure catalog");
    let opal_id = catalog
        .cards
        .iter()
        .find(|card| card.oracle_id == "de2440de-e948-4811-903c-0bbe376ff64d")
        .unwrap()
        .id;
    assert!(
        catalog
            .abilities
            .iter()
            .any(|ability| ability.named_conjure_definition == Some(opal_id))
    );
}
