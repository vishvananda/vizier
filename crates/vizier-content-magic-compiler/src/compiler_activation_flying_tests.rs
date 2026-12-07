use vizier_rules::IntegerComparison;

use crate::{
    AbilityAst, ActivationCondition, ActivationConditionValue, ReminderPolicy, RulesTextRenderer,
    default_ruleset, draft_evidence, load_cardpack,
};

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000352","name":"Generic Conditional Flier","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human Scout","oracle_text":"{0}: This creature gains flying until end of turn. Activate only if you control a creature with flying.","power":"2","toughness":"2"}"#;

pub(crate) fn assert_controlled_flying_creature_condition_is_typed() {
    let compiled = crate::compile_oracle_fixture(SOURCE, &default_ruleset().expect("ruleset"))
        .expect("flying creature activation condition");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, .. }
            if activation.conditions == [ActivationCondition {
                value: ActivationConditionValue::ActivatorControlsCreatureWithFlying,
                comparison: IntegerComparison::GreaterThanOrEqual,
                operand: 1,
            }]
    ));

    let evidence = draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(SOURCE, &evidence).expect("artifact");
    let loaded = load_cardpack(&bytes).expect("loaded artifact");
    assert_eq!(
        loaded.catalog.abilities[0]
            .activation
            .as_ref()
            .expect("activation")
            .conditions,
        [ActivationCondition {
            value: ActivationConditionValue::ActivatorControlsCreatureWithFlying,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }]
    );
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&loaded.catalog).expect("rendered text"),
        "{0}: This creature gains flying until end of turn. Activate only if you control a creature with flying."
    );
}
