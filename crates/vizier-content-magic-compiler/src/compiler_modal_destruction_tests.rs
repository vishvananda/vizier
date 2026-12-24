use crate::{
    CoverageStatus, GrantedKeyword, PermanentType, ReminderPolicy, RulesTextRenderer,
    TargetSpecPredicate, build_catalog, default_ruleset, ruleset_for_cards,
};

pub(crate) fn run() {
    modal_destruction_composes_typed_modes_and_renders_without_source();
    modal_composition_rejects_unrepresented_modes_and_headers();
    modal_destruction_reuses_targets_and_regeneration_in_activated_abilities();
}

fn modal_destruction_composes_typed_modes_and_renders_without_source() {
    let ruleset = default_ruleset().expect("ruleset");
    for (header, first, second, maximum) in [
        (
            "Choose one",
            "Destroy target creature with flying.",
            "Destroy target artifact.",
            1,
        ),
        (
            "Choose one",
            "Destroy target artifact.",
            "Destroy target creature with defender.",
            1,
        ),
        (
            "Choose one",
            "Generic Modal Spell deals 3 damage to target creature.",
            "Destroy target artifact.",
            1,
        ),
        (
            "Choose one or both",
            "Destroy target artifact.",
            "Destroy target nonbasic land.",
            2,
        ),
    ] {
        let text = format!("{header} —\n• {first}\n• {second}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000004501",
            "name": "Generic Modal Spell", "layout": "normal", "mana_cost": "{1}{R}",
            "type_line": "Instant", "oracle_text": text,
        });
        let mut compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("modal spell");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        let ability = &mut compiled.abilities[0];
        let choice = ability.spec.mode_choice.as_ref().expect("modal choice");
        assert_eq!(
            (choice.minimum, choice.maximum, choice.modes.len()),
            (1, maximum, 2)
        );
        assert_eq!(ability.modes.len(), 2);
        for mode in &ability.modes {
            assert!(mode.verification.worst_case_work > 0);
            assert!(
                !mode
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
            );
        }
        // The modes lower through node lowering: each mode's program is its
        // behavior, and a filter beyond permanent types is the object
        // predicate.
        for ((instruction, mode), compiled) in [first, second]
            .into_iter()
            .zip(&choice.modes)
            .zip(&ability.modes)
        {
            assert!(mode.effects.is_empty());
            let predicate = &mode.targets[0].predicate;
            if instruction == "Destroy target artifact." {
                assert_eq!(
                    *predicate,
                    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact])
                );
                assert!(compiled.program.operations.iter().any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObject,
                        ..
                    }
                )));
            }
            let required = if instruction.contains("with flying") {
                Some(vizier_rules::ObjectPredicate::Keyword(
                    GrantedKeyword::Flying.runtime_tag(),
                ))
            } else if instruction.contains("with defender") {
                Some(vizier_rules::ObjectPredicate::Keyword(
                    GrantedKeyword::Defender.runtime_tag(),
                ))
            } else if instruction.contains("nonbasic land") {
                Some(vizier_rules::ObjectPredicate::Not(Box::new(
                    vizier_rules::ObjectPredicate::Supertype(
                        vizier_content_magic::Supertype::Basic.runtime_tag(),
                    ),
                )))
            } else {
                None
            };
            if let Some(required) = required {
                let TargetSpecPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::Permanent,
                    predicate: vizier_rules::ObjectPredicate::All(atoms),
                    ..
                } = predicate
                else {
                    panic!("{instruction}: {predicate:?}");
                };
                assert!(atoms.contains(&required), "{instruction}: {atoms:?}");
            }
        }
        ability.source = "not Oracle text".to_owned();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:#?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rendered"), text);
    }
}

fn modal_composition_rejects_unrepresented_modes_and_headers() {
    for text in [
        "Choose one —\n• Destroy target artifact.\n• Nonsense.",
        "Choose one —\n• Destroy target artifact with wings.\n• Destroy target land.",
        "Choose one —\n• Destroy target artifact.",
        "Choose two —\n• Destroy target artifact.",
        "Choose one —\n• Destroy target artifact.\nDestroy target land.",
        "Choose one —\n• Destroy target artifact.\n• Destroy target creature with defender and flying.",
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(text, &[]).is_err(),
            "{text}"
        );
    }
}

fn modal_destruction_reuses_targets_and_regeneration_in_activated_abilities() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004502",
        "name": "Generic Modal Device", "layout": "normal", "type_line": "Artifact",
        "oracle_text": "{1}: Choose one —\n• Destroy target artifact. It can't be regenerated.\n• Destroy target nonbasic land.",
    });
    let compiled =
        crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("modal activation");
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    assert!(compiled.abilities[0].spec.activation.is_some());
    // Node lowering: the first mode destroys without regeneration.
    assert!(compiled.abilities[0].spec.mode_choice.is_some());
    assert!(
        compiled.abilities[0].modes[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ConstBool { value: false, .. }
            ))
    );
    assert!(
        compiled.abilities[0].modes[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DestroyObject,
                    ..
                }
            ))
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:#?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rendered"),
        source["oracle_text"].as_str().expect("text")
    );
}
