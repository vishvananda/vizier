use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn coven_forms_compile_roundtrip_and_render() {
    for (kind, text) in [
        (
            "Instant",
            "Target creature gets +2/+2 until end of turn.\nCoven — Then if you control three or more creatures with different powers, draw a card.",
        ),
        (
            "Creature",
            "Coven — At the beginning of combat on your turn, if you control three or more creatures with different powers, this creature gains flying until end of turn.",
        ),
        (
            "Creature",
            "Coven — At the beginning of combat on your turn, if you control three or more creatures with different powers, this creature gains trample until end of turn.",
        ),
        (
            "Creature",
            "Coven — At the beginning of combat on your turn, if you control three or more creatures with different powers, this creature gains lifelink until end of turn.",
        ),
        (
            "Creature",
            "Coven — {T}: Add {G}. Activate only if you control three or more creatures with different powers.",
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009701",
            "name":"Generic Coven", "layout":"normal", "type_line":kind, "oracle_text":text,
            "power":"2", "toughness":"2", "keywords":["Coven"]})
        .to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
        assert_ne!(
            card.coverage.status,
            crate::CoverageStatus::Unsupported,
            "{text}: {:?}",
            card.coverage
        );
        if let Some(activation) = card.abilities[0].spec.activation.as_ref() {
            assert_eq!(
                activation.conditions,
                [crate::ActivationCondition {
                    value: crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount,
                    comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
                    operand: 3,
                }]
            );
        }
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}

#[test]
fn coven_guard_registers_do_not_alias_other_intervening_conditions() {
    use crate::{EffectCondition, TriggerConditionSpec};
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009702",
        "name": "Generic Coven", "layout": "normal", "type_line": "Creature",
        "oracle_text": "Coven — At the beginning of combat on your turn, if you control three or more creatures with different powers, this creature gains flying until end of turn.",
        "power": "2", "toughness": "2",
    }).to_string();
    let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
    let mut spec = crate::AbilitySpec::from_ast(&card.abilities[0].ast);
    for conditions in [
        vec![
            EffectCondition::ControllerDistinctCreaturePowersAtLeast(3),
            EffectCondition::ObjectAttackedThisTurn,
        ],
        vec![
            EffectCondition::ObjectAttackedThisTurn,
            EffectCondition::ControllerDistinctCreaturePowersAtLeast(3),
        ],
        vec![
            EffectCondition::ControllerDistinctCreaturePowersAtLeast(3),
            EffectCondition::ControllerDistinctCreaturePowersAtLeast(4),
        ],
    ] {
        spec.trigger.as_mut().unwrap().intervening_condition =
            Some(TriggerConditionSpec::All(conditions));
        let program = crate::compiler_trigger_condition::program(&spec).unwrap();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}
