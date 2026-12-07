use crate::EffectSpec;

pub(crate) fn assert_intrinsic_cant_be_blocked_compiles_and_renders() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Unblockable Creature","layout":"normal","mana_cost":"{U}","type_line":"Creature — Illusion","oracle_text":"This creature can't be blocked.","power":"2","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("intrinsic unblockable creature");
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.spec.effects,
        [EffectSpec::StaticCantBeBlockedByWalls(
            crate::ability_spec::BlockProhibition::All,
        )]
    );
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&ability.program)
            .expect("valid static restriction"),
        vizier_content_magic::StaticRestriction::CantBeBlocked,
    );
    let base_ruleset = crate::default_ruleset().expect("ruleset");
    let ruleset = crate::ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("plain text"),
        "This creature can't be blocked."
    );
}

pub(crate) fn assert_wall_only_restriction_is_not_intrinsic_unblockable() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "This creature can't be blocked by Walls.",
        "Creature",
    );
    assert_eq!(
        card.abilities[0].spec.effects,
        [EffectSpec::StaticCantBeBlockedByWalls(
            crate::ability_spec::BlockProhibition::Walls,
        )]
    );
}
