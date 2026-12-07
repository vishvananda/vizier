use super::*;

pub(crate) fn oracle_label_adds_no_intrinsic_keyword_and_event_round_trips() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for instruction in [
        "draw a card.",
        "surveil 1.",
        "each opponent loses 1 life.",
        "target player mills two cards.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ee01",
            "name": "Generic Observer", "layout": "normal", "type_line": "Creature",
            "power": "1", "toughness": "4", "keywords": ["Eerie"],
            "oracle_text": format!("Eerie — Whenever an enchantment you control enters and whenever you fully unlock a Room, {instruction}"),
        }).to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("typed Oracle trigger");
        assert_eq!(compiled.abilities.len(), 1, "the label is not a keyword");
        let trigger = compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .expect("trigger");
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(trigger.subject, TriggerSubject::Any);
        assert!(!trigger.exclude_source);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Enchantment
            ]))
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load");
        assert_eq!(
            loaded.catalog.abilities[0]
                .trigger
                .as_ref()
                .expect("trigger")
                .additional_events,
            [TriggerEventKind::RoomFullyUnlocked]
        );
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).expect("text"),
            format!(
                "Eerie — Whenever an enchantment you control enters and whenever you fully unlock a Room, {instruction}"
            )
        );
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    }
}

pub(crate) fn renderer_refuses_mutants_that_erase_either_condition() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ee02",
        "name": "Generic Observer", "layout": "normal", "type_line": "Creature",
        "power": "1", "toughness": "4", "keywords": ["Eerie"],
        "oracle_text": "Eerie — Whenever an enchantment you control enters and whenever you fully unlock a Room, draw a card.",
    }).to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_json_line(&source, &ruleset).expect("card");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    for mutation in 0..5 {
        let mut mutant = catalog.clone();
        let trigger = mutant.abilities[0].trigger.as_mut().expect("trigger");
        match mutation {
            0 => trigger.additional_events.clear(),
            1 => trigger.event = TriggerEventKind::RoomFullyUnlocked,
            2 => trigger.controller_scope = TriggerControllerScope::Any,
            3 => trigger.object_filter = None,
            4 => trigger.to_zone = Some(AbilityZone::Graveyard),
            _ => unreachable!("bounded mutation table"),
        }
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!report.is_complete(), "mutation {mutation} must refuse");
    }
}

pub(crate) fn assert_contract() {
    oracle_label_adds_no_intrinsic_keyword_and_event_round_trips();
    super::target_counter_contract::targeted_counter_roundtrips_and_refuses_changed_target_axes();
    renderer_refuses_mutants_that_erase_either_condition();
}
