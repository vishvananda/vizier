pub(crate) fn sleep_with_the_fishes_compiles_all_three_clauses() {
    let source = r#"{"oracle_id":"48533a2d-1bdb-40a6-939e-9c8337e0dc5a","name":"Sleep with the Fishes","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature and you create a 1/1 blue Fish creature token with \"This token can't be blocked.\"\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
    crate::compiler::assert_packet_artifact_round_trip(source);
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("default ruleset"))
            .expect("Sleep with the Fishes compiles");
    let entry = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .expect("entry trigger");
    assert_eq!(
        entry.spec.trigger.as_ref().unwrap().subject,
        crate::TriggerSubject::Source
    );
    assert!(matches!(
        entry.spec.effects.as_slice(),
        [
            crate::EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::AttachedObject,
            },
            crate::EffectSpec::CreateToken { token, .. },
        ] if token.abilities.len() == 1
    ));
    assert!(entry.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));
    assert!(
        compiled
            .abilities
            .iter()
            .any(|ability| matches!(ability.ast, crate::AbilityAst::StaticEffects { .. }))
    );
}
