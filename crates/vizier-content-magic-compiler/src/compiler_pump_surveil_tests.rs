use vizier_rules::{ActionKind, Operation};

pub(crate) fn targeted_pump_then_surveil_is_one_ordered_rendered_spell() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle_text = "Target creature gets -3/-0 until end of turn.\nSurveil 2. (Look at the top two cards of your library, then put any number of them into your graveyard and the rest on top of your library in any order.)";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ca15",
        "name": "Generic Pump Then Surveil",
        "layout": "normal",
        "type_line": "Instant",
        "oracle_text": oracle_text,
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &ruleset).expect("compiled spell");

    assert_eq!(compiled.abilities.len(), 1);
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.mechanic_id,
        crate::catalog_builder::display::NODE_SPELL
    );
    let pump = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        .expect("temporary pump");
    let inspect = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    ..
                }
            )
        })
        .expect("surveil inspection");
    let reorder = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            )
        })
        .expect("surveil choice");
    assert!(pump < inspect && inspect < reorder);

    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&artifact).expect("decode");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), artifact);
    crate::catalog_ability_shapes(&loaded.catalog).expect("typed shapes");
    let catalog = loaded.catalog;
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("plain text"),
        "Target creature gets -3/-0 until end of turn.\nSurveil 2."
    );
}
