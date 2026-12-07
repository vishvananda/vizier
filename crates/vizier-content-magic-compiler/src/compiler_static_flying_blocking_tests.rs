use crate::{ReminderPolicy, RulesTextRenderer, StaticOperation};

pub(super) fn flying_blocking_requirement_compiles_decodes_and_renders() {
    let oracle_text = "All creatures with flying able to block this creature do so.";
    let source = r#"{"oracle_id":"d18e60ed-ab6e-4b73-88f6-caa3f8e9c78e","name":"Talruum Piper","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Minotaur","oracle_text":"All creatures with flying able to block this creature do so.","power":"3","toughness":"3"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("flying blocking rule");
    let ability = compiled.abilities.last().expect("static ability");
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, flying_only: true }]
            if selector.object_relation == crate::StaticObjectRelation::Source
                && selector.permanent_types.is_empty()
    ));
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::MustBeBlockedByAllFlying)
    );

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let contribution = catalog.abilities[0]
        .static_contributions
        .first()
        .expect("source requirement");
    assert_eq!(
        contribution.selector.object_relation,
        crate::StaticObjectRelation::Source
    );
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        oracle_text
    );
}
