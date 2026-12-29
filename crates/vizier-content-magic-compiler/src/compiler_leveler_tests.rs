use super::*;
fn source(text: &str, layout: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000711", "name":"Generic Leveler", "layout":layout,
        "type_line":"Creature — Human", "mana_cost":"{G}", "oracle_text":text, "power":"2", "toughness":"2",
        "keywords":["Level Up", "Trample"]}).to_string()
}
pub(crate) fn level_frames_compile_render_and_round_trip() {
    let text = "Level up {2}{G}\nLEVEL 1-3\n4/4\nLEVEL 4+\n6/6\nTrample";
    let ruleset = crate::default_ruleset().unwrap();
    let source = source(text, "leveler");
    let (path, compiled) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&serde_json::from_str(&source).unwrap(), &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{compiled:?}");
    let compiled = compiled.unwrap();
    assert!(
        compiled
            .abilities
            .iter()
            .all(|ability| ability.spec.effects.is_empty())
    );
    assert!(compiled.card.keywords.is_empty());
    assert_eq!(
        compiled
            .abilities
            .iter()
            .map(|a| a.level_range)
            .collect::<Vec<_>>(),
        vec![None, Some((1, Some(3))), Some((4, None)), Some((4, None))]
    );
    assert_eq!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .timing,
        crate::ActivationTiming::Sorcery
    );
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let decoded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
    let report = crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
        .render_card(decoded.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&decoded.catalog).unwrap(), text);
}
pub(crate) fn bands_preserve_other_ability_owners_and_reject_near_misses() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Level up {U}\nLEVEL 0-2\n1/3\nFlying\nLEVEL 3+\n2/4\n{T}: Draw a card.",
        "Level up {0}\nLEVEL 1-1\n3/2\nLEVEL 2+\n4/3\nTrample",
    ] {
        let compiled = crate::compile_json_line(&source(text, "leveler"), &ruleset).unwrap();
        assert!(compiled.abilities.last().unwrap().level_range.is_some());
    }
    for text in [
        "Level up {G}\nLEVEL 3-1\n4/4",
        "Level up {G}\nLEVEL 1+\n4/4\nLEVEL 2+\n6/6",
        "Level up {G}\nLEVEL 1-3\nTrample",
        "Level up {T}\nLEVEL 1+\n4/4",
        "Level up {G}\nLEVEL 1+ extra\n4/4",
    ] {
        assert!(
            crate::compile_json_line(&source(text, "leveler"), &ruleset).is_err(),
            "{text}"
        );
    }
    assert_eq!(symbol("LEVEL 5–9"), Some((5, Some(9))));
}

#[test]
fn printed_level_up_activation_has_the_keyword_mechanic() {
    let rules = crate::default_ruleset().unwrap();
    let compile = |name: &str,
                   layout: &str,
                   type_line: &str,
                   power: &str,
                   toughness: &str,
                   text: &str,
                   keywords: serde_json::Value| {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000712", "name": name,
            "layout": layout, "type_line": type_line, "mana_cost": "{W}",
            "oracle_text": text, "power": power, "toughness": toughness, "keywords": keywords
        }))
        .unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{card:?}");
        card.unwrap()
    };
    let student = compile(
        "Student of Warfare",
        "leveler",
        "Creature — Human Knight",
        "1",
        "1",
        "Level up {W}\nLEVEL 2-6\n3/3\nFirst strike\nLEVEL 7+\n4/4\nDouble strike",
        serde_json::json!(["Level Up", "First strike", "Double strike"]),
    );
    let activation = &student.abilities[0];
    assert!(activation.spec.activation.is_some());
    assert_eq!(activation.mechanic_id, "keyword.level_up");
    assert_eq!(activation.syntax_form, "keyword.level_up");
    assert!(
        student
            .abilities
            .iter()
            .skip(1)
            .all(|ability| ability.mechanic_id != "keyword.level_up")
    );

    let ordinary = compile(
        "Birds of Paradise",
        "normal",
        "Creature — Bird",
        "0",
        "1",
        "Flying\n{T}: Add one mana of any color.",
        serde_json::json!(["Flying"]),
    );
    assert!(
        ordinary
            .abilities
            .iter()
            .all(|ability| ability.mechanic_id != "keyword.level_up")
    );
}
