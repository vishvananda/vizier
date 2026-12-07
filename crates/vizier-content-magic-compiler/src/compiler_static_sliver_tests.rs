use crate::{AbilityAst, EffectSpec, StaticObjectRelation};

pub(super) fn assert_all_sliver_creatures_compile_to_a_global_power_toughness_modifier() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001238","name":"Generic Sliver Lord","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures get +1/+1.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("generic Sliver lord compiles");

    assert_eq!(compiled.abilities.len(), 1);
    assert!(
        matches!(
            &compiled.abilities[0].ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                    power: 1,
                    toughness: 1,
                    selector,
                    keyword: None,
                }] if selector.subtypes == ["Sliver"]
                    && selector.object_relation == StaticObjectRelation::Any)
        ),
        "unexpected typed ability: {:#?}",
        compiled.abilities[0].ast
    );

    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack artifact");
    let loaded = crate::load_cardpack(&bytes).expect("cardpack loads");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("plain rules text");
    assert_eq!(rendered, "All Sliver creatures get +1/+1.");
}
