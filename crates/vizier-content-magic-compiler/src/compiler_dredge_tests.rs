use super::*;

pub(crate) fn numeric_dredge_is_graveyard_only_typed_and_rendered() {
    let base = crate::default_ruleset().unwrap();
    for text in [
        "Dredge 0",
        "Dredge 1",
        "Dredge 3",
        "Dredge 12",
        "Flying, dredge 2",
        "Dredge 1\nDredge 3",
        "Dredge 3 (If you would draw a card, you may mill three cards instead. If you do, return this card from your graveyard to your hand.)",
    ] {
        let keywords = if text.contains("Flying") {
            vec!["Flying", "Dredge"]
        } else {
            vec!["Dredge"]
        };
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d301", "name":"Generic Graveyard Subject", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"2", "keywords":keywords}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &base).unwrap();
        for ability in &compiled.abilities {
            assert!(
                matches!(&ability.ast, AbilityAst::StaticEffects { active_zones, .. } if active_zones == &[AbilityZone::Graveyard])
            );
            assert!(matches!(
                crate::decode_static_restriction(&ability.program),
                Ok(crate::StaticRestriction::Dredge { .. })
            ));
        }
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let plain = rendered.plain_text(&catalog).unwrap();
        let keywords = keywords.into_iter().map(str::to_owned).collect::<Vec<_>>();
        if text.starts_with("Flying") {
            assert!(plain.to_lowercase().starts_with("flying"), "{plain}");
            assert!(plain.contains("Dredge 2"), "{plain}");
        } else {
            assert_eq!(
                crate::normalize_oracle_for_comparison(&plain, &keywords).unwrap(),
                crate::normalize_oracle_for_comparison(text, &keywords).unwrap()
            );
        }
    }
}

pub(crate) fn malformed_dredge_and_corrupted_programs_are_refused() {
    let base = crate::default_ruleset().unwrap();
    for text in [
        "",
        "Dredge",
        "Dredge X",
        "Dredge -1",
        "Dredge +2",
        "Dredge 4294967296",
        "Dredge 3 damage",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d302", "name":"Generic Near Miss", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"2", "keywords":["Dredge"]}).to_string();
        assert!(
            crate::compile_oracle_fixture(&source, &base).is_err(),
            "{text}"
        );
    }
    for bad in [-1, i64::from(u32::MAX) + 1] {
        let mut p = program(3);
        p.operations[0] = Operation::ConstInt {
            out: Register::new(0, ValueType::Int),
            value: bad,
        };
        assert!(crate::decode_static_restriction(&p).is_err());
    }
    let mut p = program(3);
    p.kind = ProgramKind::Resolution;
    assert!(crate::decode_static_restriction(&p).is_err());
}
