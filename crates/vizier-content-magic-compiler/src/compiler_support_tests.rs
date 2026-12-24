use super::targets;
use crate::AbilityKind;

#[test]
pub(crate) fn oracle_support_quantities_costs_and_cantrip_roundtrip() {
    crate::compiler_support_temporary_control::tests::support_and_temporary_control_compile_as_one_spell_with_both_target_groups();
    let rules = crate::default_ruleset().unwrap();
    for (text, types, kind, maximum, draw) in [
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
        let mut expected = targets(maximum, kind != AbilityKind::Spell);
        if card.abilities[0].display.is_some() && kind != AbilityKind::Spell {
            expected[0].predicate = crate::oracle_node::bindings_tests::another_creature();
        }
        assert_eq!(spec.targets, expected, "{text}");
        let program = &card.abilities[0].program;
        assert!(program.operations.iter().any(|op| {
            matches!(op, vizier_rules::Operation::Simultaneous { maximum: bound, .. }
                if *bound == maximum)
        }));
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

#[test]
fn zero_support_compiles_in_each_ability_frame() {
    let rules = crate::default_ruleset().unwrap();
    for (text, types) in [
        ("Support 0.", "Instant"),
        ("{0}: Support 0.", "Creature"),
        ("When this creature enters, support 0.", "Creature"),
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
        assert!(card.abilities[0].spec.targets.is_empty(), "{text}");
    }
}

/// A support spell lowers from its node: one distinct group of up to its
/// count of creatures, read as the group's still-legal targets, and the
/// display template of its printed text. Display and behavior come from
/// the same node, so no renderer decodes the program to check them.
pub(crate) fn support_targets_a_distinct_group_of_up_to_its_count() {
    let source = r#"{"oracle_id":"9a50418c-3cdc-4e3e-b02c-6da646093120","name":"Lead by Example","layout":"normal","type_line":"Instant","mana_cost":"{1}{G}","keywords":["Support"],"oracle_text":"Support 2."}"#;
    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(source, &rules).expect("printed support spell");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    let [group] = ability.targets.as_slice() else {
        panic!("one target group: {:?}", ability.targets);
    };
    assert_eq!((group.minimum, group.maximum), (0, 2));
    assert!(group.distinct);
    assert_ne!(group.predicate, crate::TargetPredicate::Player);
    assert!(ability.display.is_some());
    let program = &catalog.programs[ability.programs.resolution.unwrap().index() as usize];
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
            maximum: 2,
            ..
        }
    )));
}
