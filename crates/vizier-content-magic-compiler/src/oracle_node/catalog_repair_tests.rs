//! Catalog admission for global keyword grants.

#[test]
fn other_permanent_keyword_grants_pass_catalog_admission() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Other permanents you control have indestructible.",
        "Other legendary permanents you control have indestructible.",
        "Other permanents you control have hexproof.",
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f501",
            "name": "Grant Probe", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Legendary Artifact", "oracle_text": text,
        }))
        .unwrap();
        let node = compiler.compile(&source, &rules).unwrap();
        assert!(
            crate::catalog_builder::display::is_node_lowered(&node.abilities[0]),
            "{text}"
        );
        assert!(node.abilities[0].spec.effects.is_empty(), "{text}");
        assert!(node.abilities[0].static_selector.is_some());
        crate::compile_catalog(
            &rules,
            vec![node],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap_or_else(|err| panic!("{text}: {err:?}"));
    }
}

#[test]
fn absence_of_a_counter_gates_a_source_attack_restriction() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "08a5445b-e9e6-44c3-9bc4-aff1b91c18a7",
        "name": "Pipsqueak, Rebel Strongarm", "layout": "normal",
        "mana_cost": "{2}{W}", "type_line": "Legendary Creature — Human Rebel Ally",
        "oracle_text": "Pipsqueak can't attack alone unless he has a +1/+1 counter on him.",
        "power": "4", "toughness": "4"
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let node = compiler.compile(&source, &rules).unwrap();
    assert!(crate::catalog_builder::display::is_node_lowered(
        &node.abilities[0]
    ));
    crate::compile_catalog(
        &rules,
        vec![node],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}

#[test]
fn printed_global_grants_pass_catalog_admission() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (id, name, cost, type_line, text, power, toughness, keywords) in [
        (
            "216cb26e-8da9-478b-bfbc-8030f7adee72",
            "Avacyn, Angel of Hope",
            "{5}{W}{W}{W}",
            "Legendary Creature — Angel",
            "Flying, vigilance, indestructible\nOther permanents you control have indestructible.",
            Some("8"),
            Some("8"),
            vec!["Flying", "Vigilance", "Indestructible"],
        ),
        (
            "a8abc5db-4e0b-488d-898a-8109690d5099",
            "Avacyn's Memorial",
            "{5}{W}{W}{W}",
            "Legendary Artifact",
            "Indestructible\nOther legendary permanents you control have indestructible.",
            None,
            None,
            vec!["Indestructible"],
        ),
        (
            "abd62af0-c17d-4f62-af15-9ea83037b990",
            "Privileged Position",
            "{2}{G/W}{G/W}{G/W}",
            "Enchantment",
            "({G/W} can be paid with either {G} or {W}.)\nOther permanents you control have hexproof. (They can't be the targets of spells or abilities your opponents control.)",
            None,
            None,
            vec![],
        ),
        (
            "af7d7da5-aff5-48e1-901a-f81257a85f71",
            "The Walls of Ba Sing Se",
            "{8}",
            "Legendary Artifact Creature — Wall",
            "Defender\nOther permanents you control have indestructible.",
            Some("0"),
            Some("30"),
            vec!["Defender"],
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": type_line, "oracle_text": text, "power": power, "toughness": toughness,
            "keywords": keywords,
        }))
        .unwrap();
        let card = compiler
            .compile(&source, &rules)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(
            card.abilities
                .iter()
                .any(|a| crate::catalog_builder::display::is_node_lowered(a)
                    && a.source.contains("Other")),
            "{name}"
        );
        crate::compile_catalog(
            &rules,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}
