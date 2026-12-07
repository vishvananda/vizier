use super::*;

#[test]
pub(crate) fn oracle_support_quantities_costs_and_cantrip_roundtrip() {
    crate::compiler_support_temporary_control::tests::support_and_temporary_control_compile_as_one_spell_with_both_target_groups();
    let rules = crate::default_ruleset().unwrap();
    for (text, types, kind, maximum, draw) in [
        ("Support 0.", "Instant", AbilityKind::Spell, 0, None),
        (
            "{0}: Support 0.",
            "Creature",
            AbilityKind::Activated,
            0,
            None,
        ),
        (
            "When this creature enters, support 0.",
            "Creature",
            AbilityKind::Triggered,
            0,
            None,
        ),
        ("Support 1.", "Sorcery", AbilityKind::Spell, 1, None),
        ("Support 6.", "Instant", AbilityKind::Spell, 6, None),
        (
            "When this enchantment enters, support 2.",
            "Enchantment",
            AbilityKind::Triggered,
            2,
            None,
        ),
        (
            "When this artifact enters, support 1.",
            "Artifact",
            AbilityKind::Triggered,
            1,
            None,
        ),
        (
            "{0}: Support 1.",
            "Artifact",
            AbilityKind::Activated,
            1,
            None,
        ),
        (
            "{4}{G}{W}: Support 2.",
            "Creature",
            AbilityKind::Activated,
            2,
            None,
        ),
        (
            "When this creature enters, support 3.",
            "Creature",
            AbilityKind::Triggered,
            3,
            None,
        ),
        (
            "Support 2.\nDraw a card.",
            "Sorcery",
            AbilityKind::Spell,
            2,
            Some(1),
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009141",
            "name": "Generic Support Subject", "layout": "normal", "type_line": types,
            "oracle_text": text, "keywords": ["Support"],
            "power": if types == "Creature" { Some("2") } else { None },
            "toughness": if types == "Creature" { Some("3") } else { None },
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &rules)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(card.abilities.len(), 1, "{text}");
        let spec = &card.abilities[0].spec;
        assert_eq!(spec.kind, kind);
        assert_eq!(spec.targets, targets(maximum, kind != AbilityKind::Spell));
        let program = &card.abilities[0].program;
        if maximum == 0 {
            assert_eq!(program.operations, [vizier_rules::Operation::Return]);
        } else {
            assert!(program.operations.iter().any(|op| {
                matches!(op, vizier_rules::Operation::Simultaneous { maximum: bound, .. }
                    if *bound == maximum)
            }));
        }
        assert_eq!(
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::DrawProposal),
            draw.is_some(),
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::catalog_ability_shapes(&catalog)
            .expect("admissible target contracts");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert_eq!(rendered, text);
    }
}

pub(crate) fn support_rejects_changed_target_contracts() {
    let source = r#"{"oracle_id":"9a50418c-3cdc-4e3e-b02c-6da646093120","name":"Lead by Example","layout":"normal","type_line":"Instant","mana_cost":"{1}{G}","keywords":["Support"],"oracle_text":"Support 2."}"#;
    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(source, &rules).expect("printed support spell");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    for axis in 0..5 {
        let mut mutant = catalog.clone();
        let ability = &mut mutant.abilities[0];
        match axis {
            0 => ability.targets[0].distinct = false,
            1 => ability.targets[0].minimum = 1,
            2 => ability.targets[0].predicate = crate::TargetPredicate::Player,
            3 => {
                let program =
                    &mut mutant.programs[ability.programs.resolution.unwrap().index() as usize];
                let vizier_rules::Operation::ConstInt { value, .. } = &mut program.operations[2]
                else {
                    panic!("expected fixed amount");
                };
                *value = 2;
            }
            _ => ability.kind = AbilityKind::Static,
        }
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(
            !report.is_complete(),
            "support mutation {axis} was accepted"
        );
    }
}
