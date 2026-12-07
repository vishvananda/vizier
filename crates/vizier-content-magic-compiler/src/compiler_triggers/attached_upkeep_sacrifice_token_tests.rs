pub(crate) fn parasitic_implant_oracle_text_compiles_to_the_composed_trigger() {
    let source = r#"{"oracle_id":"4fc0f58c-5f7f-4a32-8f14-cae696672beb","name":"Parasitic Implant","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of your upkeep, enchanted creature's controller sacrifices it and you create a 1/1 colorless Phyrexian Myr artifact creature token.","keywords":["Enchant"]}"#;
    crate::compiler::assert_packet_artifact_round_trip(source);
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("default ruleset"))
            .expect("Parasitic Implant compiles");
    let trigger = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .expect("upkeep trigger");
    let spec = trigger.spec.trigger.as_ref().expect("trigger spec");
    assert_eq!(spec.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(
        spec.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(spec.subject, crate::TriggerSubject::AttachedObject);
    assert!(matches!(
        trigger.spec.effects.as_slice(),
        [
            crate::EffectSpec::SacrificeBoundObject,
            crate::EffectSpec::CreateToken { .. },
        ]
    ));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SacrificeObject,
            ..
        }
    )));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));
}
