pub(crate) fn run() {
    choose_two_lowers_distinct_modes_and_renders_printed_text();
    choose_two_rejects_incomplete_or_modified_instructions();
    choose_two_token_and_search_modes_keep_their_own_bindings();
    ordered_opponent_life_mode_keeps_both_events_and_its_target();
}

fn ordered_opponent_life_mode_keeps_both_events_and_its_target() {
    use crate::TargetSpecPredicate;
    use vizier_rules::{Operation, ProposalKind};

    let text = "Choose two —\n• Target opponent loses 2 life and you gain 2 life.\n• Target creature gets -2/-2 until end of turn.";
    let compiled = crate::compiler_modal::compile_test_modal(text, &[]).unwrap();
    let ability = &compiled.abilities[0];
    let mode = &ability.spec.mode_choice.as_ref().unwrap().modes[0];
    assert_eq!(
        mode.targets[0].predicate,
        TargetSpecPredicate::OpponentPlayer
    );
    let ops = &ability.modes[0].program.operations;
    assert!(matches!(
        ops.first(),
        Some(Operation::ValidateTarget { .. })
    ));
    assert_eq!(
        ops.iter()
            .filter(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                }
            ))
            .count(),
        2
    );

    for text in [
        text,
        "Choose two —\n• Target player loses 2 life and you gain 2 life.\n• Target creature gets -2/-2 until end of turn.",
    ] {
        let compiled = crate::compiler_modal::compile_test_modal(text, &[]).unwrap();
        let linked =
            ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&compiled))
                .unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }

    for clause in [
        "Target opponent loses 2 life and you gain 3 life.",
        "You gain 2 life and target opponent loses 2 life.",
    ] {
        let text =
            format!("Choose two —\n• {clause}\n• Target creature gets -2/-2 until end of turn.");
        let other = crate::compiler_modal::compile_test_modal(&text, &[]).unwrap();
        assert_ne!(
            other.abilities[0].modes[0].program,
            ability.modes[0].program
        );
    }
}

use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};

fn choose_two_lowers_distinct_modes_and_renders_printed_text() {
    let ruleset = default_ruleset().unwrap();
    for (type_line, prefix) in [("Instant", ""), ("Artifact", "{1}: ")] {
        for mode_count in 2..=4 {
            let instructions = [
                "Destroy target artifact.",
                "Destroy target land.",
                "Exile target enchantment.",
                "Destroy target creature.",
            ];
            let text = format!(
                "{prefix}Choose two —\n• {}",
                instructions[..mode_count].join("\n• ")
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000004701",
                "name": "Generic Two Mode Source", "layout": "normal",
                "mana_cost": "{1}", "type_line": type_line, "oracle_text": text,
            });
            let mut compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            assert_eq!(compiled.abilities.len(), 1);
            let ability = &mut compiled.abilities[0];
            let choice = ability.spec.mode_choice.as_ref().unwrap();
            assert_eq!((choice.minimum, choice.maximum), (2, 2));
            assert_eq!(choice.modes.len(), mode_count);
            assert_eq!(ability.modes.len(), mode_count);
            assert!(ability.modes.iter().all(|mode| {
                !mode
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
            }));
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}

fn choose_two_rejects_incomplete_or_modified_instructions() {
    for text in [
        "Choose two —\n• Destroy target artifact.",
        "Choose two —\n• Destroy target artifact.\n• Nonsense.",
        "Choose two —\n• Destroy target artifact.\nDestroy target land.",
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(text, &[]).is_err(),
            "{text}"
        );
    }
    // A mode may be chosen twice when the text permits it (rule 700.2d).
    let repeated = crate::compiler_modal::compile_test_modal(
        "Choose two. You may choose the same mode more than once.\n• Destroy target artifact.\n• Destroy target land.",
        &[],
    )
    .expect("node-lowered repeated modes");
    let choice = repeated.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert!(choice.allow_repetition);
    assert_eq!((choice.minimum, choice.maximum), (2, 2));
}

fn choose_two_token_and_search_modes_keep_their_own_bindings() {
    let ruleset = default_ruleset().unwrap();
    let text = "Choose two —\n• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\n• Create a 1/1 white Human creature token.\n• Create a Food token. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004702",
        "name": "Generic Two Mode Value", "layout": "normal",
        "mana_cost": "{2}{G}", "type_line": "Sorcery", "oracle_text": text, "keywords": ["Food"],
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
    assert_eq!(
        compiled.coverage.status,
        CoverageStatus::Parsed,
        "{:#?}",
        compiled.coverage
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    let choice = catalog
        .abilities
        .iter()
        .find_map(|ability| ability.mode_choice.as_ref())
        .unwrap();
    assert!(choice.modes[0].token_definitions.is_empty());
    assert_eq!(choice.modes[1].token_definitions.len(), 1);
    assert_eq!(choice.modes[2].token_definitions.len(), 1);
    assert_ne!(
        choice.modes[1].token_definitions,
        choice.modes[2].token_definitions
    );
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    // Attributed displays omit the parenthetical Food reminder.
    let (attributed, _) = text.split_once(" (").unwrap();
    assert_eq!(report.plain_text(&catalog).unwrap(), attributed);
    let evidence =
        crate::draft_evidence(&[crate::compile_oracle_fixture(&source, &ruleset).unwrap()])
            .unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(
        loaded
            .catalog
            .abilities
            .iter()
            .find_map(|ability| ability.mode_choice.as_ref())
            .unwrap(),
        choice
    );
}
