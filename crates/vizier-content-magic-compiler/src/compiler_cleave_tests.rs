use crate::OracleGrammarCompiler;

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007148", "name":"Generic Cleave Spell", "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Instant", "oracle_text":text, "keywords":["Cleave"]}).to_string()
}

#[test]
fn cleave_compiles_both_forms_and_roundtrips_cost_targets_and_effects() {
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for body in [
        "Destroy target [attacking] creature.",
        "Destroy target [nonblack] creature.",
        "Target creature [you control] gets +2/+2 until end of turn.",
        "Target creature gets +2/+2 [and gains flying] until end of turn.",
        "Target creature [you control] gets +2/+2 [and gains flying] until end of turn.",
    ] {
        let text = format!(
            "Cleave {{5}}{{W}} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\n{body}"
        );
        let input = source(&text);
        let compiled = grammar.compile_json_line(&input, &ruleset).expect(body);
        let mut without_flags: serde_json::Value = serde_json::from_str(&input).unwrap();
        without_flags["keywords"] = serde_json::json!([]);
        let inferred = grammar
            .compile_json_line(&without_flags.to_string(), &ruleset)
            .unwrap();
        assert_eq!(compiled.abilities[0].spec, inferred.abilities[0].spec);
        let forms = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert!(forms.extension.cleave.is_some());
        assert!(forms.extension.overload.is_none());
        assert_eq!(forms.modes[0].targets.len(), 1);
        assert_eq!(forms.modes[1].targets.len(), 1);
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = grammar
            .compile_cardpack_artifact(&input, &evidence)
            .unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        let forms = loaded.catalog.abilities[0].mode_choice.as_ref().unwrap();
        assert_eq!(
            loaded
                .catalog
                .cost(forms.cleave.as_ref().unwrap().mana_cost)
                .unwrap()
                .symbols,
            vec![
                crate::ManaSymbol::Generic(5),
                crate::ManaSymbol::Kind(vizier_content_magic::ManaKind::White)
            ]
        );
        assert_ne!(forms.modes[0].program, forms.modes[1].program);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(rendered, format!("Cleave {{5}}{{W}}\n{body}"));
    }
}

#[test]
fn cleave_brackets_and_costs_are_exact_and_fail_closed() {
    assert_eq!(
        crate::compiler_cleave::forms("Draw [two] cards. [Gain 2 life.]").unwrap(),
        (
            "Draw two cards. Gain 2 life.".to_owned(),
            "Draw cards.".to_owned()
        )
    );
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Destroy target [attacking] creature.",
        "Cleave\nDestroy target [attacking] creature.",
        "Cleave W\nDestroy target [attacking] creature.",
        "Cleave {W}, pay 2 life\nDestroy target [attacking] creature.",
        "Cleave {W}\nCleave {2}{W}\nDestroy target [attacking] creature.",
        "Cleave {W}\nDestroy target [attacking creature.",
        "Cleave {W}\nDestroy target attacking] creature.",
        "Cleave {W}\nDestroy target [[attacking]] creature.",
        "Cleave {W}\nUnknown verb [attacking] creature.",
    ] {
        assert!(
            grammar.compile_json_line(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
}

#[test]
fn printed_alchemists_retrieval_cleave_preserves_nonland_and_controller_targets() {
    use crate::{TargetSpecControllerRelation, TargetSpecPredicate};
    let input = serde_json::json!({
        "oracle_id": "8651da8e-9b2c-4530-a521-aea490ad88d4",
        "name": "Alchemist's Retrieval",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": "Instant",
        "oracle_text": "Cleave {1}{U} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nReturn target nonland permanent [you control] to its owner's hand.",
        "keywords": ["Cleave"]
    }).to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let compiled = grammar.compile_json_line(&input, &ruleset).unwrap();
    let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert_eq!(choice.modes.len(), 2);
    let mut normal = crate::compiler_zone_move::nonland_permanent_predicate();
    let TargetSpecPredicate::PermanentCharacteristics { controller, .. } = &mut normal else {
        panic!("nonland predicate must preserve controller restriction");
    };
    *controller = TargetSpecControllerRelation::SourceController;
    assert_eq!(choice.modes[0].targets[0].predicate, normal);
    assert_eq!(
        choice.modes[1].targets[0].predicate,
        crate::compiler_zone_move::nonland_permanent_predicate()
    );
    assert_eq!(choice.modes[0].effects, choice.modes[1].effects);
    assert_ne!(
        choice.modes[0].targets[0].predicate,
        choice.modes[1].targets[0].predicate
    );
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let artifact = grammar
        .compile_cardpack_artifact(&input, &evidence)
        .unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(
        text,
        "Cleave {1}{U}\nReturn target nonland permanent [you control] to its owner's hand."
    );
}

#[test]
fn printed_dig_up_retains_distinct_mode_owned_library_searches() {
    use crate::EffectSpec;
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let printed = "Cleave {1}{B}{B}{G} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nSearch your library for a [basic land] card, [reveal it,] put it into your hand, then shuffle.";
    let source = serde_json::json!({
        "oracle_id": "ae96fe7e-8d89-4f44-9cc4-3c9b124fdc4b", "name": "Dig Up",
        "layout": "normal", "mana_cost": "{G}", "type_line": "Sorcery",
        "oracle_text": printed, "keywords": ["Cleave"]
    })
    .to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("printed Dig Up");
    let ability = &compiled.abilities[0];
    assert!(ability.spec.resolution_object_choice.is_none());
    let modes = &ability.spec.mode_choice.as_ref().unwrap().modes;
    assert_eq!(modes.len(), 2);
    for mode in modes {
        assert!(matches!(
            mode.effects.as_slice(),
            [EffectSpec::SelectedLibraryEffects { .. }]
        ));
    }
    assert_eq!(ability.modes.len(), 2);
    let contains_reveal = |index: usize| {
        ability.modes[index].program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        })
    };
    assert!(contains_reveal(0));
    assert!(!contains_reveal(1));
    for mode in &ability.modes {
        assert!(mode.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }
        )));
    }
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "Cleave {1}{B}{B}{G}\nSearch your library for a [basic land] card, [reveal it,] put it into your hand, then shuffle."
    );
}

#[test]
fn printed_path_of_peril_retains_exact_cleave_and_mana_value_filter() {
    let input = serde_json::json!({
        "oracle_id": "d41987b0-2ea0-4cc7-8608-70c486db76eb",
        "name": "Path of Peril", "layout": "normal", "mana_cost": "{1}{B}{B}",
        "type_line": "Sorcery", "keywords": ["Cleave"],
        "oracle_text": "Cleave {4}{W}{B}\nDestroy all creatures [with mana value 2 or less]."
    })
    .to_string();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = grammar.compile_json_line(&input, &ruleset).unwrap();
    let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert!(matches!(choice.modes[0].effects.as_slice(),
        [crate::EffectSpec::DestroyAll { selector: crate::PermanentSelector::CardTypesAtMostManaValue(types, 2), regeneration_allowed: true }]
        if types == &[crate::PermanentType::Creature]));
    assert!(matches!(choice.modes[1].effects.as_slice(),
        [crate::EffectSpec::DestroyAll { selector: crate::PermanentSelector::CardTypes(types), regeneration_allowed: true }]
        if types == &[crate::PermanentType::Creature]));
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let artifact = grammar
        .compile_cardpack_artifact(&input, &evidence)
        .unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    assert_eq!(
        rendered,
        "Cleave {4}{W}{B}\nDestroy all creatures [with mana value 2 or less]."
    );
    let forms = loaded.catalog.abilities[0].mode_choice.as_ref().unwrap();
    assert!(forms.cleave.is_some());
    assert_ne!(forms.modes[0].program, forms.modes[1].program);
    let normal = loaded.catalog.program(forms.modes[0].program).unwrap();
    let paid = loaded.catalog.program(forms.modes[1].program).unwrap();
    assert!(normal.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetByManaValue,
            ..
        }
    )));
    assert!(!paid.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetByManaValue,
            ..
        }
    )));
}
