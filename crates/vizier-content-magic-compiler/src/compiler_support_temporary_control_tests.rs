use crate::{AbilityAst, EffectDuration, default_ruleset};
use vizier_rules::{Operation, ProposalKind, SelectorKind};

pub(crate) fn support_and_temporary_control_compile_as_one_spell_with_both_target_groups() {
    crate::compiler_temporary_control::tests::temporary_control_is_typed_and_round_trips_with_scry(
    );
    let source = serde_json::json!({
        "oracle_id": "a729a684-9171-4ca9-83ad-1d199afad7bb",
        "name": "Press into Service",
        "layout": "normal",
        "mana_cost": "{4}{R}",
        "type_line": "Sorcery",
        "colors": ["R"],
        "keywords": ["Support"],
        "oracle_text": "Support 2. (Put a +1/+1 counter on each of up to two target creatures.)\nGain control of target creature until end of turn. Untap that creature. It gains haste until end of turn."
    })
    .to_string();
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset)
        .expect("support and temporary control spell");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("ruleset links the composed spell");
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked)
        .expect("catalog contains the composed spell");
    assert_eq!(catalog.abilities.len(), 1);
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
        .expect("evidence records the composed spell");
    let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
        .expect("cardpack artifact compiles the composed spell");
    let loaded = crate::load_cardpack(&artifact).expect("cardpack artifact reloads");
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Support 2.\nGain control of target creature until end of turn. Untap that creature. It gains haste until end of turn."
    );
    let oracle: crate::CardSource = serde_json::from_str(&source).unwrap();
    let normalized = |text: &str| {
        crate::normalize_oracle_for_card_comparison(text, &oracle.keywords, &oracle.name).unwrap()
    };
    assert_eq!(
        normalized(&report.plain_text(&catalog).unwrap()),
        normalized(oracle.oracle_text.as_deref().unwrap()),
    );
    let loaded_report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(loaded_report.is_complete(), "{:?}", loaded_report.errors);
    assert_eq!(
        normalized(&loaded_report.plain_text(&loaded.catalog).unwrap()),
        normalized(oracle.oracle_text.as_deref().unwrap()),
    );
    for axis in 0..4 {
        let mut changed = catalog.clone();
        let ability = &mut changed.abilities[0];
        match axis {
            0 => ability.targets[0].minimum = 1,
            1 => ability.targets[0].distinct = false,
            2 => ability.targets[1].maximum = 2,
            _ => ability.programs.continuous.reverse(),
        }
        let report = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
            .render_card(changed.cards[0].id);
        assert!(
            !report.is_complete(),
            "changed axis {axis} must be rejected"
        );
    }

    assert_eq!(compiled.abilities.len(), 1);
    let AbilityAst::SpellEffects(spell) = &compiled.abilities[0].ast else {
        panic!("expected one composed spell ability");
    };
    assert_eq!(spell.targets.len(), 2);
    assert_eq!(spell.targets[0].maximum, 2);
    assert_eq!(spell.targets[1].minimum, 1);
    assert_eq!(spell.targets[1].maximum, 1);
    assert_eq!(spell.effects.len(), 4);
    assert_eq!(spell.duration, Some(EffectDuration::UntilEndOfTurn));

    let program = &compiled.abilities[0].program;
    ruleset
        .verify(program)
        .expect("combined resolution program verifies");
    assert_eq!(compiled.abilities[0].continuous_programs.len(), 2);
    for contribution in &compiled.abilities[0].continuous_programs {
        ruleset
            .verify(contribution)
            .expect("temporary control contribution verifies");
    }
    let group_selections = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::LegalTargetsInGroup,
                    ..
                }
            )
        })
        .count();
    assert_eq!(group_selections, 2);
    let support_loop = program.operations.iter().find_map(|operation| {
        if let Operation::Simultaneous {
            maximum: 2,
            operations,
        } = operation
            && let [
                Operation::ForEach {
                    maximum: 2,
                    operations,
                    ..
                },
            ] = operations.as_slice()
        {
            Some(operations)
        } else {
            None
        }
    });
    assert!(support_loop.is_some_and(|operations| {
        operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            )
        })
    }));
    assert!(
        program
            .operations
            .iter()
            .any(|operation| { matches!(operation, Operation::ForEach { maximum: 1, .. }) })
    );
}
