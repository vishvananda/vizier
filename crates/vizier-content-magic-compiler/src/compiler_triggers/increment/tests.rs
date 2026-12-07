use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

pub(crate) fn assert_contract() {
    oracle_forms_compile_render_and_roundtrip();
    near_miss_metadata_does_not_supply_increment();
    decoder_refuses_changed_trigger_comparison_and_counter();
}

fn source(text: &str) -> String {
    let keywords = ["Increment", "Flying", "Reach", "Flash"]
        .into_iter()
        .filter(|word| {
            text.to_ascii_lowercase()
                .contains(&word.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e100", "name": "Generic Incrementing Subject",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords
    }).to_string()
}

fn oracle_forms_compile_render_and_roundtrip() {
    let rules = default_ruleset().unwrap();
    for (text, count) in [
        ("Increment", 1),
        (
            "Increment (Whenever you cast a spell, if the amount of mana you spent is greater than this creature's power or toughness, put a +1/+1 counter on this creature.)",
            1,
        ),
        ("Reach\nIncrement", 1),
        ("Flash\nIncrement", 1),
        ("Increment\nIncrement", 2),
    ] {
        let source = source(text);
        let card = compile_json_line(&source, &rules).unwrap();
        assert_eq!(
            card.abilities
                .iter()
                .filter(|ability| ability.mechanic_id == "keyword.increment")
                .count(),
            count
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        crate::catalog_ability_shapes(catalog).unwrap();
        let increments = catalog
            .abilities
            .iter()
            .filter(|ability| vizier_content_magic::is_increment_keyword(catalog, ability))
            .count();
        assert_eq!(
            increments,
            if text == "Increment\nIncrement" { 2 } else { 1 }
        );
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(catalog).unwrap();
            assert_eq!(rendered.matches("Increment").count(), count, "{rendered}");
            assert_eq!(
                rendered.contains("amount of mana you spent"),
                policy == ReminderPolicy::Standard
            );
        }
    }
}

fn near_miss_metadata_does_not_supply_increment() {
    let rules = default_ruleset().unwrap();
    for text in ["Increments", "Incremental", "Increment 2"] {
        assert!(compile_json_line(&source(text), &rules).is_err(), "{text}");
    }
    let card = compile_json_line(
        &source("Whenever a creature you control enters, put a +1/+1 counter on this creature."),
        &rules,
    )
    .unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(
        catalog
            .abilities
            .iter()
            .all(|ability| { !vizier_content_magic::is_increment_keyword(&catalog, ability) })
    );
}

fn decoder_refuses_changed_trigger_comparison_and_counter() {
    let rules = default_ruleset().unwrap();
    let card = compile_json_line(&source("Increment"), &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = catalog.abilities[0].clone();
    assert!(
        vizier_content_magic::is_increment_keyword(&catalog, &ability),
        "{ability:#?}\n{:#?}",
        catalog.program(ability.programs.resolution.unwrap())
    );
    for mutation in 0..4 {
        let mut changed = ability.clone();
        let trigger = changed.trigger.as_mut().unwrap();
        match mutation {
            0 => trigger.exclude_source = true,
            1 => trigger.controller_scope = crate::TriggerControllerScope::Any,
            2 => trigger.condition_program = None,
            3 => trigger.captures.clear(),
            _ => unreachable!(),
        }
        assert!(!vizier_content_magic::is_increment_keyword(
            &catalog, &changed
        ));
    }
    for mutate_condition in [true, false] {
        let mut card = compile_json_line(&source("Increment"), &rules).unwrap();
        if mutate_condition {
            let program = card.abilities[0].condition_program.as_mut().unwrap();
            let vizier_rules::Operation::CompareInt { comparison, .. } = &mut program.operations[1]
            else {
                panic!("comparison");
            };
            *comparison = vizier_rules::IntegerComparison::GreaterThanOrEqual;
        } else {
            let vizier_rules::Operation::ConstInt { value, .. } =
                &mut card.abilities[0].program.operations[0]
            else {
                panic!("counter amount");
            };
            *value = 2;
        }
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(!vizier_content_magic::is_increment_keyword(
            &catalog,
            &catalog.abilities[0]
        ));
    }
}
