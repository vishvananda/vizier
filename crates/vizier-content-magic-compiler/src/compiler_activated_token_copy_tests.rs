pub(crate) fn compiles_activated_hasty_copy_with_next_end_step_exile() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000001263",
        "name": "Generic Activation Subject", "layout": "normal", "mana_cost": "{2}",
        "type_line": "Creature — Shapeshifter", "power": "2", "toughness": "3",
        "oracle_text": "{T}: Create a token that's a copy of this creature, except it has haste. Exile that token at the beginning of the next end step.",
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
        .expect("hasty token copy");
    let ability = &compiled.abilities[0];
    assert!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .taps_source
    );
    assert!(ability.spec.targets.is_empty());
    crate::compiler::assert_packet_artifact_round_trip(&source);
}

#[test]
fn printed_myr_propagator_compiles_and_renders_plain_self_copy() {
    let source = r#"{"oracle_id":"d071e2fc-3be8-4168-afa9-ba34edad18b9","name":"Myr Propagator","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Myr","oracle_text":"{3}, {T}: Create a token that's a copy of this creature.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("printed self-copy source");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&artifact).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0].plain_text(&pack.catalog).unwrap(),
        "{3}, {T}: Create a token that's a copy of this creature."
    );
}
