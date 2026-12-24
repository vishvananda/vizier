use super::*;

pub(crate) fn assert_fixed_damage_targets_creature_or_planeswalker_and_renders() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c043","name":"Generic Ember","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Generic Ember deals 4 damage to target creature or planeswalker."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("generic ember compiles");
    assert_eq!(compiled.abilities.len(), 1);
    // Node lowering records the frame only; the program and text are checked below.
    if !crate::catalog_builder::display::is_node_lowered(&compiled.abilities[0]) {
        assert_eq!(
            compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::CreatureOrPlaneswalker
        );
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(4),
                recipient: EffectRecipient::Target,
            })]
        ));
    }
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rules text"),
        "Generic Ember deals 4 damage to target creature or planeswalker."
    );
}

pub(crate) fn assert_damage_then_scry_compiles_and_renders() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c045","name":"Generic Firenado","layout":"normal","mana_cost":"{4}{R}","type_line":"Sorcery","oracle_text":"Generic Firenado deals 5 damage to target creature or planeswalker. Scry 1. (Look at the top card of your library. You may put that card on the bottom.)"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .unwrap_or_else(|coverage| panic!("generic damage then scry: {coverage:?}"));
    assert_eq!(compiled.abilities.len(), 1);
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rules text"),
        "Generic Firenado deals 5 damage to target creature or planeswalker. Scry 1."
    );
}
