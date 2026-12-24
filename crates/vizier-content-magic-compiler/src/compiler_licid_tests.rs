use crate::{ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence, load_cardpack};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ac11",
        "name": "Generic Reversible Aura", "layout": "normal", "mana_cost": "{2}{U}",
        "type_line": "Creature — Licid", "power": "2", "toughness": "2", "oracle_text": text,
    })
    .to_string()
}

fn clause(color: &str) -> String {
    format!(
        "{{{color}}}, {{T}}: This creature loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay {{{color}}} to end this effect."
    )
}

pub(crate) fn every_mana_kind_compiles_and_round_trips_typed_program_and_text() {
    let rules = default_ruleset().unwrap();
    for color in ["W", "U", "B", "R", "G", "C"] {
        let text = clause(color);
        let source = source(&text);
        let compiled =
            crate::compile_oracle_fixture(&source, &rules).expect("generic Aura form compiles");
        assert_eq!(compiled.abilities.len(), 2);
        assert_eq!(
            compiled
                .abilities
                .iter()
                .filter(|ability| ability.intrinsic)
                .count(),
            1
        );
        let evidence = draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&artifact).unwrap();
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(rendered, text);
        assert!(loaded.catalog.registries.subtypes.id_for("Aura").is_some());
        let ability = loaded
            .catalog
            .ability(loaded.catalog.faces[0].abilities[0])
            .unwrap();
        let program = loaded
            .catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(vizier_content_magic::licid::decode_resolution(program).is_some());
        let mut mutant = program.clone();
        mutant.operations.remove(0);
        assert!(vizier_content_magic::licid::decode_resolution(&mutant).is_none());
    }
}

pub(crate) fn near_misses_are_refused_without_erasing_a_clause() {
    let rules = default_ruleset().unwrap();
    for (from, to) in [
        ("target creature", "target artifact"),
        (
            "You may pay {U}",
            "You may pay {U}, Sacrifice this creature",
        ),
        ("enchant creature", "enchant artifact"),
        ("loses this ability", "loses all abilities"),
        ("end this effect.", "end this effect. Draw a card."),
        ("You may pay {U}", "You may pay {T}"),
    ] {
        let text = clause("U").replace(from, to);
        if let Ok(card) = crate::compile_oracle_fixture(&source(&text), &rules) {
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(rendered, text);
        }
    }
}

pub(crate) fn attached_abilities_compile_with_the_same_transformation() {
    let rules = default_ruleset().unwrap();
    for suffix in [
        "Enchanted creature has fear. (It can't be blocked except by artifact creatures and/or black creatures.)",
        "Enchanted creature has haste.",
        "Enchanted creature has flying.",
        "{G}: Regenerate enchanted creature.",
    ] {
        let input = source(&format!("{}\n{suffix}", clause("G")));
        let mut input: serde_json::Value = serde_json::from_str(&input).unwrap();
        if suffix.starts_with("{G}") {
            input["keywords"] = serde_json::json!(["Regenerate"]);
        }
        let result = crate::compile_oracle_fixture(&input.to_string(), &rules);
        let compiled = result.unwrap_or_else(|error| panic!("{suffix}: {error:?}"));
        let evidence =
            draft_evidence(&[compiled]).unwrap_or_else(|error| panic!("{suffix}: {error:?}"));
        crate::compile_oracle_fixture_artifact(&input.to_string(), &evidence)
            .unwrap_or_else(|error| panic!("{suffix}: {error:?}"));
    }
}

#[test]
fn reversible_aura_links_a_noninitial_activation_to_its_granted_enchant() {
    use crate::oracle_node::CompilePath;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let text = format!(
        "{{1}}: You gain 1 life.\n{}",
        clause("U").replace("pay {U}", "pay {R}")
    );
    let card = serde_json::from_str(&source(&text)).unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let [_, parent, enchant] = compiled.abilities.as_slice() else {
        panic!("one printed ability plus the activation and its grant")
    };
    assert!(parent.intrinsic && !enchant.intrinsic);
    assert_eq!(
        vizier_content_magic::licid::decode_resolution(&parent.program),
        Some((crate::ManaKind::Red, enchant.ordinal))
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    let parent = catalog.ability(catalog.faces[0].abilities[1]).unwrap();
    assert!(vizier_content_magic::licid::enchant_ability(&catalog, parent).is_some());
}
