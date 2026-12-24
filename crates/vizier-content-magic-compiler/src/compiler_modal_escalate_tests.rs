pub(crate) fn printed_costs_and_cardinality_reject_near_misses() {
    let ruleset = crate::default_ruleset().unwrap();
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
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e5ca", "name":"Generic Escalate Subject", "layout":"normal", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":text, "keywords":["Escalate"]}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let choice = catalog.abilities[0].mode_choice.as_ref().unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.modes.len()),
            (1, 3, 3)
        );
        assert!(choice.escalate.is_some());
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
    let unblocked_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5ce",
        "name": "Unblocked Control", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{U}", "oracle_text": "Target creature can't be blocked this turn."
    })
    .to_string();
    let unblocked = crate::compile_oracle_fixture(&unblocked_source, &rules)
        .expect("ordinary unblocked control");

    let pair_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5cd",
        "name": "Keyword Pair Control", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{G}", "oracle_text": "Target creature gains hexproof and indestructible until end of turn."
    }).to_string();
    let pair = crate::compile_oracle_fixture(&pair_source, &rules).expect("ordinary pair control");
    let emitted = &ability.modes[2];
    assert_eq!(emitted.program, pair.abilities[0].program);
    assert_eq!(
        emitted.continuous_programs,
        pair.abilities[0].continuous_programs
    );
    assert_eq!(emitted.continuous_programs.len(), 2);
    assert_ne!(emitted.program, unblocked.abilities[0].program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&pair)).unwrap();
    let catalog = crate::build_catalog(vec![pair], &linked).unwrap();
    let pair_report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(pair_report.is_complete(), "{:?}", pair_report.errors);
    assert_eq!(
        pair_report.plain_text(&catalog).unwrap(),
        "Target creature gains hexproof and indestructible until end of turn."
    );

    let ambiguous = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e5cf",
        "name": "Ambiguous Modes", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{G}", "keywords": ["Escalate"],
        "oracle_text": "Escalate {G}\nChoose one or both —\n• Target creature can't be blocked this turn.\n• Target creature gains hexproof and indestructible until end of turn."
    }).to_string();
    // When node lowering distinguishes their programs the catalog can
    // select the contributions of the correct mode by program ID.
    if let Ok(resolved) = crate::compile_oracle_fixture(&ambiguous, &rules) {
        let modes = &resolved.abilities[0].modes;
        assert_eq!(modes.len(), 2);
        assert_ne!(modes[0].program, modes[1].program);
        assert_eq!(modes[1].continuous_programs, emitted.continuous_programs);
    }

    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
}
