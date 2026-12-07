fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000006f70", "name":"Generic Opus Observer", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":text, "keywords":["Opus"]}).to_string()
}

pub(crate) fn payment_effects_compile_and_roundtrip() {
    let base = crate::default_ruleset().unwrap();
    for body in [
        "draw a card. Then discard a card unless five or more mana was spent to cast that spell.",
        "target player mills three cards. If five or more mana was spent to cast that spell, that player mills ten cards instead.",
        "put a +1/+1 counter on this creature. If five or more mana was spent to cast that spell, put two +1/+1 counters on this creature instead.",
        "put a +1/+1 counter on this creature. If five or more mana was spent to cast that spell, add an amount of {R} equal to this creature's power.",
    ] {
        for label in ["Opus — ", ""] {
            let text = format!("{label}Whenever you cast an instant or sorcery spell, {body}");
            let json = source(&text);
            let card = crate::compile_oracle_fixture(&json, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(card.abilities.len(), 1);
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                crate::normalize_oracle_for_comparison(&rendered, &["Opus".into()]).unwrap(),
                crate::normalize_oracle_for_comparison(&text, &["Opus".into()]).unwrap()
            );
            assert_eq!(
                loaded.catalog.abilities[0]
                    .trigger
                    .as_ref()
                    .unwrap()
                    .captures,
                [crate::TriggerCapture::SpellManaSpent]
            );
        }
    }
}

pub(crate) fn label_and_metadata_do_not_invent_a_rule() {
    assert!(
        crate::compile_oracle_fixture(&source("Opus"), &crate::default_ruleset().unwrap()).is_err()
    );
}

pub(crate) fn rendering_refuses_changed_payment_and_trigger_contracts() {
    let base = crate::default_ruleset().unwrap();
    let text = "Opus — Whenever you cast an instant or sorcery spell, put a charge counter on this creature. If seven or more mana was spent to cast that spell, put three charge counters on this creature instead.";
    let card = crate::compile_oracle_fixture(&source(text), &base).unwrap();
    let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &ruleset).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert!(
        report
            .plain_text(&catalog)
            .unwrap()
            .contains("seven or more mana")
    );
    for mutation in 0..5 {
        let mut corrupt = catalog.clone();
        let trigger = corrupt.abilities[0].trigger.as_mut().unwrap();
        match mutation {
            0 => trigger.controller_scope = crate::TriggerControllerScope::Any,
            1 => trigger.additional_events = vec![crate::TriggerEventKind::SpellCopied],
            2 => trigger.captures.clear(),
            3 => {
                let id = corrupt.abilities[0].programs.resolution.unwrap();
                if let vizier_rules::Operation::CompareInt { comparison, .. } =
                    &mut corrupt.programs[id.index() as usize].operations[1]
                {
                    *comparison = vizier_rules::IntegerComparison::LessThan;
                }
            }
            4 => {
                let id = corrupt.abilities[0].programs.resolution.unwrap();
                corrupt.programs[id.index() as usize].operations.insert(
                    0,
                    vizier_rules::Operation::ConstInt {
                        out: vizier_rules::Register::new(90, vizier_rules::ValueType::Int),
                        value: 42,
                    },
                );
            }
            _ => unreachable!(),
        }
        let report = crate::RulesTextRenderer::new(&corrupt, crate::ReminderPolicy::None)
            .render_card(corrupt.cards[0].id);
        assert!(!report.is_complete(), "mutation {mutation}");
    }
}
