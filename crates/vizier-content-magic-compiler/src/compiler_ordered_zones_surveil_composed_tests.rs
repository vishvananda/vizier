use vizier_rules::ActionKind;

pub(crate) fn destroy_then_surveil_is_one_spell_program_in_oracle_order() {
    let ruleset = crate::default_ruleset().expect("base ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000220",
        "name": "Generic Destroy Then Surveil",
        "layout": "normal",
        "mana_cost": "{3}{B}{B}",
        "type_line": "Sorcery",
        "keywords": ["Surveil"],
        "oracle_text": "Destroy target creature.\nSurveil 2. (Look at the top two cards of your library, then put any number of them into your graveyard and the rest on top of your library in any order.)",
    })
    .to_string();
    let card = crate::compile_json_line(&source, &ruleset).expect("destroy then surveil spell");

    assert_eq!(card.abilities.len(), 1, "{:?}", card.abilities);
    let ability = &card.abilities[0];
    assert_eq!(ability.mechanic_id, "zone.destroy_then_surveil_clauses");
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            crate::ability_spec::EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::Target,
                ..
            },
            crate::ability_spec::EffectSpec::ReorderRegionTop { count: 2, .. }
        ]
    ));

    let action_position = |kind| {
        ability
            .program
            .operations
            .iter()
            .position(|operation| {
                matches!(operation, vizier_rules::Operation::ApplyAction { kind: actual, .. } if *actual == kind)
            })
            .expect("action in combined spell program")
    };
    let destroy = action_position(ActionKind::DestroyObject);
    let inspect = action_position(ActionKind::InspectLibraryTop);
    let reorder = action_position(ActionKind::ReorderRegionTop);
    assert!(destroy < inspect && inspect < reorder);

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("ruleset for combined spell");
    let catalog =
        crate::build_catalog(vec![card.clone()], &linked).expect("combined spell catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("plain rendered text");
    assert_eq!(text, "Destroy target creature.\nSurveil 2.");
    let mut reordered = catalog.clone();
    reordered.programs[0].operations.swap(inspect, reorder);
    let report = crate::RulesTextRenderer::new(&reordered, crate::ReminderPolicy::None)
        .render_card(reordered.cards[0].id);
    assert!(
        !report.is_complete(),
        "moving cards before inspection must not render as surveil"
    );
    let roundtrip_source = source.replace(
        "Surveil 2. (Look at the top two cards of your library, then put any number of them into your graveyard and the rest on top of your library in any order.)",
        "Surveil 2.",
    );
    let roundtrip = crate::compile_json_line(&roundtrip_source, &ruleset).expect("roundtrip");
    assert_eq!(roundtrip.abilities[0].program, ability.program);
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("codec roundtrip");
    assert_eq!(loaded.catalog.programs[0], ability.program);
}
