use crate::{AbilityAst, EffectSpec, GrantedKeyword, StaticControllerScope, StaticObjectRelation};

pub(super) fn other_subtype_keyword_grant_uses_the_controlled_other_selector() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e571","name":"Generic Giant Lord","layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Creature — Giant Warrior","oracle_text":"Other Giants you control have double strike.","power":"2","toughness":"5"}"#;
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("giant keyword grant");

    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .expect("rendered keyword grant");
    assert_eq!(rendered, "Other Giants you control have double strike.");
    assert_eq!(compiled.abilities.len(), 1);
    let AbilityAst::StaticEffects { effects, .. } = &compiled.abilities[0].ast else {
        panic!(
            "expected a static ability, got {:#?}",
            compiled.abilities[0].ast
        );
    };
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(GrantedKeyword::DoubleStrike),
        }] if selector.subtypes == ["Giant"]
            && selector.controller == StaticControllerScope::SourceController
            && selector.object_relation == StaticObjectRelation::OtherThanSource
    ));
}

pub(super) fn explicit_creature_subject_preserves_the_subtype() {
    let compiled = crate::compiler_static_power_toughness::compile_static_fixture(
        "Other Minotaur creatures you control have deathtouch.",
        "Enchantment",
    );
    assert!(
        matches!(&compiled.ast, AbilityAst::StaticEffects { effects, .. }
        if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
            selector, keyword: Some(GrantedKeyword::Deathtouch), ..
        }] if selector.subtypes == ["Minotaur"]
            && selector.permanent_types == [crate::PermanentType::Creature]))
    );
}
