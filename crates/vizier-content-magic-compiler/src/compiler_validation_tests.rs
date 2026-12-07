use super::{
    CardSource, StructuredAbility, UnsupportedReason, compile_structured_card, default_ruleset,
};

#[test]
fn structured_targeted_draw_requires_a_bounded_positive_count() {
    let ruleset = default_ruleset().expect("ruleset");
    for count in [0, u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1] {
        let source = serde_json::from_str::<CardSource>(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000027","name":"Typed Draw","layout":"normal","type_line":"Instant"}"#,
        )
        .expect("source");
        let abilities = [StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: crate::ability_spec::spell_effects(
                vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
                vec![crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: crate::NumberExpr::Constant(i64::from(count)),
                    recipient: crate::EffectRecipient::Target,
                })],
                None,
            ),
        }];

        let coverage = compile_structured_card(source, &abilities, &ruleset)
            .expect_err("out-of-bounds draw count");
        assert_eq!(
            coverage.diagnostics[0].reason,
            UnsupportedReason::InvalidSource
        );
    }
}
