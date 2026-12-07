use crate::{
    CoverageStatus, EffectSpec, GrantedKeyword, ReminderPolicy, RulesTextRenderer, build_catalog,
    compile_json_line, default_ruleset, ruleset_for_cards,
};

pub(crate) fn shadow_oracle_forms_compile_and_render() {
    let base = default_ruleset().expect("ruleset");
    for (text, keywords, expected) in [
        ("Shadow", r#"["Shadow"]"#, "Shadow"),
        (
            "Shadow (This creature can block or be blocked by only creatures with shadow.)",
            r#"["Shadow"]"#,
            "Shadow",
        ),
        ("Flying, shadow", r#"["Flying","Shadow"]"#, "Flying, Shadow"),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000ad01","name":"Generic Shadow Subject","layout":"normal","type_line":"Creature — Scout","oracle_text":"{text}","power":"2","toughness":"2","keywords":{keywords}}}"#
        );
        let compiled = compile_json_line(&source, &base).expect("shadow clause");
        assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
        assert!(compiled.abilities.is_empty());
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert!(
            report
                .plain_text(&catalog)
                .expect("reminder")
                .contains("This creature can block or be blocked by only creatures with shadow.")
        );
    }
}

pub(crate) fn shadow_grants_use_the_typed_keyword() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad02","name":"Generic Shadow Aura","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has shadow.","keywords":["Enchant"]}"#;
    let compiled =
        compile_json_line(source, &default_ruleset().expect("ruleset")).expect("shadow grant");
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    assert!(matches!(
        &compiled.abilities[1].ast,
        crate::AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                keyword: Some(GrantedKeyword::Shadow), selector, ..
            }] if selector.attached_to_source())
    ));
}

pub(crate) fn shadow_near_miss_is_rejected() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ad03","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Scout","oracle_text":"Shadows","power":"2","toughness":"2","keywords":["Shadow"]}"#;
    assert!(compile_json_line(source, &default_ruleset().expect("ruleset")).is_err());
}
