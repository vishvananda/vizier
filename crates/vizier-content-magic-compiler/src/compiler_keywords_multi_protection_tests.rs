use crate::{
    AbilityAst, EffectSpec, ManaColor, ReminderPolicy, RulesTextRenderer, build_catalog,
    default_ruleset, normalize_oracle_for_comparison, ruleset_for_cards,
};

pub(crate) fn compound_first_strike_and_two_protection_colors_compile_to_typed_effects() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000e32","name":"Any Dual Protected Knight","layout":"normal","mana_cost":"{1}{W}{W}","type_line":"Creature — Human Knight","oracle_text":"First strike, protection from black and from red (This creature deals combat damage before creatures without first strike. It can't be blocked, targeted, dealt damage, or enchanted by anything black or red.)","power":"2","toughness":"2","keywords":["First strike","Protection"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("two color protection compiles");

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[EffectSpec::StaticProtectionFromColor(vizier_content_magic::PermanentSetColor::Constant(ManaColor::Black))]
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[EffectSpec::StaticProtectionFromColor(vizier_content_magic::PermanentSetColor::Constant(ManaColor::Red))]
    ));
    assert_eq!(
        compiled.card.keywords,
        vec!["First strike".to_owned(), "Protection".to_owned()]
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&catalog).expect("rules text");
    assert_eq!(rendered, "First strike, protection from black and from red");
    let face = &catalog.faces[0];
    let current = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_current(
        face.name,
        &face.abilities,
        &face.keywords,
        &[],
    );
    assert!(current.is_complete());
    assert_eq!(current.blocks, report.blocks);
    assert!(matches!(&report.blocks[0].source,
        crate::RulesTextBlockSource::MixedClause { keywords, abilities }
        if keywords.len() == 1 && abilities.len() == 2));
    assert_eq!(
        normalize_oracle_for_comparison(&rendered, &["First strike".into(), "Protection".into()]),
        normalize_oracle_for_comparison(
            "First strike, protection from black and from red (This creature deals combat damage before creatures without first strike. It can't be blocked, targeted, dealt damage, or enchanted by anything black or red.)",
            &["First strike".into(), "Protection".into()],
        )
    );
}

pub(crate) fn composite_protection_rejects_an_unknown_color() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000e33","name":"Generic Protected Knight","layout":"normal","type_line":"Creature — Human Knight","oracle_text":"First strike, protection from black and from purple","power":"2","toughness":"2","keywords":["First strike","Protection"]}"#;
    let ruleset = default_ruleset().expect("ruleset");
    assert!(crate::compile_oracle_fixture(source, &ruleset).is_err());
}
