fn assert_target_bound_delayed_zone_triggers() {
    crate::compiler_earthbend::tests::earthbend_oracle_forms_compile_render_and_artifact_round_trip(
    );
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000275","name":"Generic Sandals","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact."}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("compiled delayed trigger");
    let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let loaded = load_cardpack(&artifact).expect("loaded artifact");

    assert!(loaded.catalog.abilities.iter().any(|ability| {
        ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.from_zone == Some(AbilityZone::Battlefield)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
        })
    }));
    assert!(loaded.catalog.programs.iter().any(|program| {
        program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            )
        })
    }));
    assert_eq!(encode_cardpack(&loaded).expect("re-encoded"), artifact);
}
