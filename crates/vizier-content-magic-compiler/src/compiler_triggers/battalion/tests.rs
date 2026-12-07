use super::*;

pub(crate) fn assert_battalion_contract() {
    battalion_effects_compile_render_and_roundtrip_without_card_identity();
    battalion_accepts_full_and_short_source_names();
    battalion_renderer_refuses_mutated_attack_subjects_and_events();
}

fn battalion_effects_compile_render_and_roundtrip_without_card_identity() {
    let base = crate::default_ruleset().unwrap();
    for (instruction, rendered) in [
        (
            "put a +1/+1 counter on this creature.",
            "put a +1/+1 counter on this creature.",
        ),
        (
            "target creature can't block this turn.",
            "target creature can't block this turn.",
        ),
        (
            "this creature deals 1 damage to any target.",
            "this creature deals 1 damage to any target.",
        ),
        (
            "this creature deals 3 damage to target creature.",
            "this creature deals 3 damage to target creature.",
        ),
        (
            "this creature gets +5/+5 until end of turn.",
            "this creature gets +5/+5 until end of turn.",
        ),
    ] {
        for label in ["Battalion — ", ""] {
            let text = format!(
                "{label}Whenever this creature and at least two other creatures attack, {instruction}"
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000ba71",
                "name": "Generic Attack Observer", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "4", "oracle_text": text, "keywords": ["Battalion"]
            })
            .to_string();
            let card = crate::compile_json_line(&source, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert!(card.card.keywords.is_empty());
            assert_eq!(
                card.abilities[0].spec.trigger.as_ref().unwrap().subject,
                TriggerSubject::SourceWithTwoOtherAttackers
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            assert_eq!(
                loaded.catalog.abilities[0]
                    .trigger
                    .as_ref()
                    .unwrap()
                    .subject,
                TriggerSubject::SourceWithTwoOtherAttackers
            );
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                format!(
                    "{label}Whenever this creature and at least two other creatures attack, {rendered}"
                )
            );
        }
    }
}

fn battalion_accepts_full_and_short_source_names() {
    for name in [
        "Generic, Attack Leader",
        "Different, Squad Captain",
        "Itself, Legion Captain",
    ] {
        for reference in [name, name.split(',').next().unwrap()] {
            let text = format!(
                "Battalion — Whenever {reference} and at least two other creatures attack, {reference} gets +5/+5 until end of turn."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000ba73",
                "name": name, "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "4", "oracle_text": text
            })
            .to_string();
            let base = crate::default_ruleset().unwrap();
            let card = crate::compile_json_line(&source, &base).unwrap();
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}

fn battalion_renderer_refuses_mutated_attack_subjects_and_events() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ba72",
        "name": "Generic Attack Observer", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "4",
        "oracle_text": "Battalion — Whenever this creature and at least two other creatures attack, put a +1/+1 counter on this creature."
    }).to_string();
    let base = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(&source, &base).unwrap();
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    for (subject, event) in [
        (
            TriggerSubject::Source,
            crate::TriggerEventKind::AttackersDeclared,
        ),
        (
            TriggerSubject::Any,
            crate::TriggerEventKind::AttackersDeclared,
        ),
        (
            TriggerSubject::LoneAttacker,
            crate::TriggerEventKind::AttackersDeclared,
        ),
        (
            TriggerSubject::SourceWithTwoOtherAttackers,
            crate::TriggerEventKind::ZoneChange,
        ),
    ] {
        let mut mutant = catalog.clone();
        let trigger = mutant.abilities[0].trigger.as_mut().unwrap();
        trigger.subject = subject;
        trigger.event = event;
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!report.is_complete());
    }
}
