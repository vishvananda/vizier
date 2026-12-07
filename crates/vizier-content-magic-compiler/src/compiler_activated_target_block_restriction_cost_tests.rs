pub(super) fn general_target_block_restriction_preserves_discard_activation_cost() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000008704",
        "name": "Generic Discard Blocking Device",
        "layout": "normal",
        "mana_cost": "{1}{R}",
        "type_line": "Creature — Spellshaper",
        "power": "1",
        "toughness": "1",
        "oracle_text": "{R}, {T}, Discard a card: Target creature can't block this turn."
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
        .expect("block restriction with discard cost");
    let ability = &compiled.abilities[0].spec;
    let activation = ability.activation.as_ref().expect("activation");
    assert!(activation.taps_source);
    assert_eq!(
        ability.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    crate::compiler::assert_packet_artifact_round_trip(&source);
}
