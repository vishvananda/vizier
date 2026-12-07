use crate::*;

fn source(text: &str) -> String {
    let mut keywords = vec!["Enlist"];
    for keyword in ["Flying", "Trample", "Ward"] {
        if text.contains(keyword) {
            keywords.insert(0, keyword);
        }
    }
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001540",
        "name":"Generic Enlist Subject", "layout":"normal", "type_line":"Creature",
        "oracle_text":text, "power":"2", "toughness":"3", "keywords":keywords})
    .to_string()
}

pub(crate) fn enlist_compiles_renders_and_roundtrips_without_card_identity() {
    for text in [
        "Enlist",
        "Enlist (As this creature attacks, you may tap a nonattacking creature you control without summoning sickness. When you do, add its power to this creature's until end of turn.)",
        "Flying\nEnlist",
        "Enlist\nTrample",
        "Ward {2}\nEnlist",
        "Enlist, enlist",
    ] {
        let json = source(text);
        let ruleset = default_ruleset().unwrap();
        let compiled = compile_json_line(&json, &ruleset).unwrap();
        let evidence = draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let count = loaded
            .catalog
            .abilities
            .iter()
            .filter(|ability| vizier_content_magic::is_enlist_keyword(&loaded.catalog, ability))
            .count();
        assert_eq!(count, if text == "Enlist, enlist" { 2 } else { 1 });
        let card: CardSource = serde_json::from_str(&json).unwrap();
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&loaded.catalog, policy)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let actual = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                normalize_oracle_for_comparison(&actual, &card.keywords).unwrap(),
                normalize_oracle_for_comparison(text, &card.keywords).unwrap(),
                "{text}"
            );
        }
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered.matches("Enlist").count(), count);
        assert!(rendered.contains("When you do, add its power"));
    }
}

pub(crate) fn enlist_refuses_near_misses_and_mutated_executable_contracts() {
    let ruleset = default_ruleset().unwrap();
    for text in ["Enlist 2", "Enlisted", "Enlist creatures"] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
    let compiled = compile_json_line(&source("Enlist"), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let mut catalog = build_catalog(vec![compiled], &linked).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(vizier_content_magic::is_enlist_keyword(&catalog, &ability));
    let mut mutant = ability.clone();
    mutant.trigger.as_mut().unwrap().event = TriggerEventKind::AttackersDeclared;
    assert!(!vizier_content_magic::is_enlist_keyword(&catalog, &mutant));
    let id = ability.programs.resolution.unwrap();
    let program = &mut catalog.programs[id.index() as usize];
    let vizier_rules::Operation::Query { inputs, .. } = &mut program.operations[0] else {
        panic!("power query");
    };
    inputs[0] = program.parameters[0];
    assert!(!vizier_content_magic::is_enlist_keyword(&catalog, &ability));
}
