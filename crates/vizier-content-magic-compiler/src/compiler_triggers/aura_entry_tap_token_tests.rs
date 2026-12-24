pub(crate) fn sleep_with_the_fishes_compiles_all_three_clauses() {
    let source = r#"{"oracle_id":"48533a2d-1bdb-40a6-939e-9c8337e0dc5a","name":"Sleep with the Fishes","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature and you create a 1/1 blue Fish creature token with \"This token can't be blocked.\"\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
    crate::compiler::assert_packet_artifact_round_trip(source);
    let ruleset = crate::default_ruleset().unwrap();
    let node = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let trigger = node
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .unwrap();
    assert!(crate::catalog_builder::display::is_node_lowered(trigger));
    assert!(trigger.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));
}
