use super::default_ruleset;

#[test]
fn borne_upon_a_wind_lowers_player_flash_permission_before_its_draw() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"ce19962d-94f9-4b2b-b668-963c0acce308","name":"Borne Upon a Wind","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"You may cast spells this turn as though they had flash.\nDraw a card.","colors":["U"],"color_identity":["U"],"keywords":[]}"#,
        &ruleset,
    )
    .expect("printed player-wide Flash permission");

    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("shared CreateRuleEffect contract");
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ConstCapturedRule {
                        value: vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash,
                        ..
                    }
                )
            })
    );

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let render = |catalog: &crate::DefinitionCatalog| {
        crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
    };
    let report = render(&catalog);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "You may cast spells this turn as though they had flash.\nDraw a card."
    );

    let ability = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let index = ability.programs.resolution.unwrap().index() as usize;
    let operations = &catalog.programs[index].operations;
    let action = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateRuleEffect,
                    ..
                }
            )
        })
        .unwrap();
    let draw = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        })
        .unwrap();
    assert!(action < draw);
}
