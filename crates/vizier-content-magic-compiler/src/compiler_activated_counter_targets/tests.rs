use super::*;
pub(crate) fn numeric_source_counter_cost_round_trips_and_renders() {
    let rules = crate::default_ruleset().unwrap();
    for (counter, expected_counter) in [
        ("ki", crate::CounterKind::Ki),
        ("charge", crate::CounterKind::Charge),
        ("+1/+1", crate::CounterKind::PlusOnePlusOne),
    ] {
        let text = format!(
            "{{1}}, Remove X {counter} counters from this creature: Tap X target creatures."
        );
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b472", "name":"Generic Counter Tapper", "layout":"normal", "type_line":"Creature — Spirit", "oracle_text":text, "power":"2", "toughness":"2"}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert!(matches!(
            compiled.abilities[0].spec.additional_costs.as_slice(),
            [AdditionalCostSpec::RemoveSourceCounters {
                counter,
                count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
            }] if *counter == expected_counter
        ));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert!(
            pack.catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::TargetsEqualChosenX)
        );
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
pub(crate) fn numeric_source_counter_cost_refuses_other_sources_and_target_shapes() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "{1}, Remove X ki counters from target creature: Tap X target creatures.",
        "{1}, Remove X ki counters from this creature: Tap X target creatures. Extra.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000b473",
            "name": "Generic Counter Tapper", "layout": "normal",
            "type_line": "Creature — Spirit", "power": "2", "toughness": "2",
            "oracle_text": text,
        })
        .to_string();
        assert!(
            crate::compile_oracle_fixture(&source, &rules).is_err(),
            "{text}"
        );
    }
}
