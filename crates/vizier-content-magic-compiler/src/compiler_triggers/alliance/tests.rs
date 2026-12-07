use super::*;

pub(crate) fn assert_alliance_contract() {
    oracle_compiles_renders_and_round_trips();
    renderer_refuses_condition_mutants();
}

fn oracle_compiles_renders_and_round_trips() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for instruction in [
        "put a +1/+1 counter on this creature.",
        "put two +2/+2 counters on this creature.",
        "this creature deals 1 damage to each opponent.",
        "this creature deals 2 damage to target opponent.",
        "Generic Observer deals 3 damage to target opponent.",
        "Generic Observer, Friend deals 2 damage to each opponent.",
        "draw a card.",
        "you gain 2 life.",
        "this creature gets +2/+3 until end of turn.",
    ] {
        let text =
            format!("Alliance — Whenever another creature you control enters, {instruction}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009701",
            "name": "Generic Observer, Friend", "layout": "normal", "type_line": "Creature",
            "oracle_text": text, "power": "1", "toughness": "4", "keywords": ["Alliance"]
        })
        .to_string();
        let card = crate::compile_json_line(&source, &ruleset).expect("compiled");
        assert_eq!(card.abilities.len(), 1, "ability word is not intrinsic");
        let spec = &card.abilities[0].spec;
        let trigger = spec.trigger.as_ref().expect("creature entry trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert!(trigger.exclude_source);
        assert_eq!(trigger.subject, TriggerSubject::Any);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature
            ]))
        );
        if instruction.contains("target opponent") {
            assert_eq!(
                spec.targets[0].predicate,
                crate::TargetSpecPredicate::OpponentPlayer
            );
        }
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        let expected = text.replace("put two", "put 2");
        assert_eq!(rendered.plain_text(&catalog).expect("rendered"), expected);
        crate::catalog_ability_shapes(&catalog).expect("typed decode");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load");
        assert_eq!(loaded.catalog.abilities, catalog.abilities);
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    }
}

fn renderer_refuses_condition_mutants() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009702", "name": "Generic Observer", "layout": "normal",
        "type_line": "Creature", "power": "1", "toughness": "4",
        "oracle_text": "Alliance — Whenever another creature you control enters, put a +1/+1 counter on this creature."
    }).to_string();
    let card = crate::compile_json_line(&source, &ruleset).expect("compiled");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    for index in 0..3 {
        let mut mutant = catalog.clone();
        let trigger = mutant.abilities[0].trigger.as_mut().unwrap();
        match index {
            0 => trigger.exclude_source = false,
            1 => trigger.controller_scope = crate::TriggerControllerScope::Any,
            _ => trigger.object_filter = None,
        }
        let rendered = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!rendered.is_complete());
    }
}
