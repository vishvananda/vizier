use super::default_ruleset;

#[test]
fn upkeep_discard_or_damage_uses_typed_result_composition() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000103","name":"Any War Machine","layout":"normal","mana_cost":"{7}","type_line":"Artifact Creature — Juggernaut","oracle_text":"Banding\nAt the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.","power":"5","toughness":"5","keywords":["Banding"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("discard-or-damage clause");
    let ability = &compiled.abilities[0];
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("discard payment");
    assert!(matches!(
        payment.cost,
        crate::ability_spec::ResolutionPaymentCostSpec::DiscardCards { count: 1 }
    ));
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEventWithResult {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::SetObjectTappedIfDamageDealtToTarget,
            ..
        }
    )));
}
