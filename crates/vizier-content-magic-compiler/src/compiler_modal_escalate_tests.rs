pub(crate) fn printed_costs_and_cardinality_reject_near_misses() {
    for cost in [
        "{2}",
        "{1}{W}",
        "{R}{R}",
        "—Discard a card.",
        "—Tap an untapped creature you control.",
    ] {
        let prefix = if cost.starts_with('—') {
            "Escalate"
        } else {
            "Escalate "
        };
        let text = format!(
            "{prefix}{cost}\nChoose one or more —\n• You gain 2 life.\n• You gain 3 life.\n• You gain 4 life."
        );
        let compiled = crate::compiler_modal::compile_test_modal(&text, &["Escalate"]).unwrap();
        let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (1, 3));
        assert!(choice.extension.escalate.is_some());
    }
    for text in [
        "Escalate\nChoose one or both —\n• You gain 2 life.\n• You gain 3 life.",
        "Escalate {T}\nChoose one or both —\n• You gain 2 life.\n• You gain 3 life.",
        "Escalate {X}\nChoose one or both —\n• You gain 2 life.\n• You gain 3 life.",
        "Escalate {2}\nChoose one —\n• You gain 2 life.\n• You gain 3 life.",
        "Escalate {2}\nChoose two —\n• You gain 2 life.\n• You gain 3 life.",
        "Escalate {2} (Pay only once.)\nChoose one or both —\n• You gain 2 life.\n• You gain 3 life.",
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(text, &["Escalate"]).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn catalog_roundtrip_and_source_blind_rendering_commit_the_cost() {
    let ruleset = crate::default_ruleset().unwrap();
    for cost in [
        "{2}",
        "{1}{W}",
        "—Discard a card.",
        "—Tap an untapped creature you control.",
    ] {
        let prefix = if cost.starts_with('—') {
            "Escalate"
        } else {
            "Escalate "
        };
        let text =
            format!("{prefix}{cost}\nChoose one or both —\n• You gain 2 life.\n• You gain 3 life.");
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e5ca", "name":"Generic Escalate Subject", "layout":"normal", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":text, "keywords":["Escalate"]}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("escalate compile");
        assert_eq!(compiled.abilities.len(), 1);
        assert!(compiled.card.keywords.is_empty());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        let mut changed = loaded.catalog.clone();
        changed.abilities[0].mode_choice.as_mut().unwrap().escalate = None;
        assert_ne!(changed.canonical_hash(), loaded.catalog.canonical_hash());
        let mut changed = compiled.abilities[0].clone();
        changed
            .spec
            .mode_choice
            .as_mut()
            .unwrap()
            .extension
            .escalate
            .as_mut()
            .unwrap()
            .mana_cost
            .symbols = vec![crate::ManaSymbol::Generic(999)];
        assert_ne!(
            changed.evidence_hash(),
            compiled.abilities[0].evidence_hash()
        );
    }
}

pub(crate) fn exemplar_modes_compile_and_render_without_source_text() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Escalate {2}\nChoose one or both —\n• Target creature gets +1/+1 until end of turn.\n• Target creature gets -1/-1 until end of turn.",
        "Escalate {3}\nChoose one or both —\n• Target creature gets +3/+0 until end of turn.\n• Target creature gains first strike until end of turn.",
        "Escalate {1}{W}\nChoose one or both —\n• Creatures you control get +2/+0 until end of turn.\n• Creatures you control get +0/+2 until end of turn.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e5cc", "name":"Generic Subject", "layout":"normal", "type_line":"Instant", "mana_cost":"{R}", "oracle_text":text.replacen('\n', " (Pay this cost for each mode chosen beyond the first.)\n", 1), "keywords":["Escalate"]}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
    }
}

#[test]
fn printed_collective_effort_compiles_and_renders() {
    let text = "Escalate—Tap an untapped creature you control. (Pay this cost for each mode chosen beyond the first.)\nChoose one or more —\n• Destroy target creature with power 4 or greater.\n• Destroy target enchantment.\n• Put a +1/+1 counter on each creature target player controls.";
    let source = serde_json::json!({"oracle_id":"a97e760a-99c8-47ea-a875-451aca913ee7", "name":"Collective Effort", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{1}{W}{W}", "oracle_text":text, "keywords":["Escalate"]}).to_string();
    let ruleset = crate::default_ruleset().unwrap();
    let compiled =
        crate::compile_oracle_fixture(&source, &ruleset).expect("printed source must compile");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&loaded.catalog).unwrap();
    assert!(
        rendered.contains("Put a +1/+1 counter on each creature target player controls."),
        "{rendered}"
    );
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn printed_collective_resistance_groups_target_keywords_and_renders() {
    use vizier_rules::{
        ActionKind, CaptureKind, ContributionKind, DurationKind, Operation, ValueType,
    };
    let text = "Escalate {G}\nChoose one or more —\n• Destroy target artifact.\n• Destroy target enchantment.\n• Target creature gains hexproof and indestructible until end of turn.";
    let oracle = text.replacen(
        '\n',
        " (Pay this cost for each mode chosen beyond the first.)\n",
        1,
    );
    let source = serde_json::json!({
        "oracle_id": "bffdfe7b-f17a-41b6-a460-80280fe497d4",
        "name": "Collective Resistance", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{1}{G}", "oracle_text": oracle, "keywords": ["Escalate"]
    })
    .to_string();
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source, &rules).expect("exact printed modes");
    let ability = &compiled.abilities[0];
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.modes.len()),
        (1, 3, 3)
    );
    assert!(choice.extension.escalate.is_some());
    let mode = &choice.modes[2];
    assert_eq!(mode.targets.len(), 1);
    assert_eq!(mode.duration, Some(crate::EffectDuration::UntilEndOfTurn));
    assert!(matches!(
        mode.effects.as_slice(),
        [
            crate::EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Hexproof,
                recipient: crate::EffectRecipient::Target
            },
            crate::EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Indestructible,
                recipient: crate::EffectRecipient::Target
            },
        ]
    ));
    let compiled_mode = &ability.modes[2];
    assert_eq!(compiled_mode.continuous_programs.len(), 2);
    let [capture] = compiled_mode.program.captures.as_slice() else {
        panic!("one shared target capture");
    };
    assert_eq!(capture.tag, 0);
    assert_eq!(capture.kind, CaptureKind::LockedTarget);
    assert_eq!(capture.value_type, ValueType::Target);
    for contribution in &compiled_mode.continuous_programs {
        // This shares a resolution shape with pump-plus-keyword modes, but
        // both typed contributions are keyword grants rather than a pump.
        assert!(matches!(
            vizier_content_magic::decode_static_operation(contribution),
            Ok(vizier_content_magic::StaticOperation::GrantKeyword { .. })
        ));
        assert_eq!(
            contribution.captures.as_slice(),
            std::slice::from_ref(capture)
        );
        assert!(contribution.operations.iter().any(|op| matches!(
            op,
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                ..
            }
        )));
    }
    assert_eq!(
        compiled_mode
            .program
            .operations
            .iter()
            .filter(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
            .count(),
        1
    );
    assert!(compiled_mode.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));

    let mut malformed = ability.spec.clone();
    malformed.mode_choice = None;
    malformed.targets = mode.targets.clone();
    malformed.effects = mode.effects.clone();
    malformed.duration = mode.duration.clone();
    assert!(crate::compiler_continuous_effect::paired_keyword_resolution(&malformed).is_some());
    if let crate::EffectSpec::GrantKeyword { recipient, .. } = &mut malformed.effects[1] {
        *recipient = crate::EffectRecipient::Source;
    } else {
        panic!("second keyword");
    }
    assert!(crate::compiler_continuous_effect::paired_keyword_resolution(&malformed).is_none());
    malformed.effects[1] = malformed.effects[0].clone();
    assert!(crate::compiler_continuous_effect::paired_keyword_resolution(&malformed).is_none());
    malformed.effects = mode.effects.clone();
    malformed.duration = None;
    assert!(crate::compiler_continuous_effect::paired_keyword_resolution(&malformed).is_none());

    let unblocked_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5ce",
        "name": "Unblocked Control", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{U}", "oracle_text": "Target creature can't be blocked this turn."
    })
    .to_string();
    let unblocked = crate::compile_oracle_fixture(&unblocked_source, &rules)
        .expect("ordinary unblocked control");
    assert_eq!(compiled_mode.program, unblocked.abilities[0].program);
    assert_ne!(
        compiled_mode.continuous_programs,
        unblocked.abilities[0].continuous_programs
    );

    let pair_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5cd",
        "name": "Keyword Pair Control", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{G}", "oracle_text": "Target creature gains hexproof and indestructible until end of turn."
    }).to_string();
    let pair = crate::compile_oracle_fixture(&pair_source, &rules).expect("ordinary pair control");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&pair)).unwrap();
    let catalog = crate::build_catalog(vec![pair], &linked).unwrap();
    let pair_report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(pair_report.is_complete(), "{:?}", pair_report.errors);
    assert_eq!(
        pair_report.plain_text(&catalog).unwrap(),
        "Target creature gains hexproof and indestructible until end of turn."
    );

    // A mode sharing the target-only resolution but having different
    // contributions cannot be distinguished by the current runtime.
    let ambiguous = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5cf",
        "name": "Ambiguous Modes", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{G}", "keywords": ["Escalate"],
        "oracle_text": "Escalate {G}\nChoose one or both —\n• Target creature can't be blocked this turn.\n• Target creature gains hexproof and indestructible until end of turn."
    }).to_string();
    assert!(crate::compile_oracle_fixture(&ambiguous, &rules).is_err());

    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
}
